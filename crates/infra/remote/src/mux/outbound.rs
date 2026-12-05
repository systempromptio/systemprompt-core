//! What this side writes on its streams, within the credit the peer granted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::bytes::write_u32;
use crate::error::{RemoteError, RemoteResult};
use crate::frame::{FRAME_MAX_PAYLOAD, FrameFlags, FrameKind, Outgoing};

use super::Mux;
use super::types::{MAX_WS_MESSAGE, OutboundMessage, ResponseHead, STREAM_WINDOW, StreamHeaders};

impl Mux {
    fn guard(&self, stream: u32) -> RemoteResult<()> {
        let Some(state) = self.streams.get(&stream) else {
            return Err(RemoteError::reset(stream, "finished"));
        };
        if let Some(error) = &state.failure {
            return Err(error.clone());
        }
        if state.sent_fin {
            return Err(RemoteError::reset(stream, "finished"));
        }
        Ok(())
    }

    fn credit(&self, stream: u32) -> u32 {
        self.streams.get(&stream).map_or(0, |state| state.credit)
    }

    // Why: claims up to `wanted` bytes of credit, one frame at most; 0 means wait
    // for a `Credit` event.
    fn take(&mut self, stream: u32, wanted: usize) -> usize {
        let Some(state) = self.streams.get_mut(&stream) else {
            return 0;
        };
        let length = wanted.min(state.credit as usize).min(FRAME_MAX_PAYLOAD);
        state.credit -= length as u32;
        length
    }

    fn push_data(&mut self, stream: u32, payload: Vec<u8>, flags: FrameFlags) {
        self.outgoing
            .push_back(Outgoing::new(FrameKind::Data, stream, flags, payload));
    }

    fn head(&mut self, stream: u32, head: &ResponseHead) -> RemoteResult<()> {
        self.guard(stream)?;
        // Why: discard-ok: a derived struct always serialises.
        let payload = serde_json::to_vec(head).unwrap_or_default();
        if payload.len() > FRAME_MAX_PAYLOAD {
            self.reset(stream, "headers-too-large");
            return Err(RemoteError::reset(stream, "headers-too-large"));
        }
        self.outgoing.push_back(Outgoing::new(
            FrameKind::Headers,
            stream,
            FrameFlags::NONE,
            payload,
        ));
        Ok(())
    }

    pub fn respond(
        &mut self,
        stream: u32,
        status: u16,
        headers: StreamHeaders,
    ) -> RemoteResult<()> {
        self.head(
            stream,
            &ResponseHead {
                status,
                headers,
                protocol: None,
            },
        )
    }

    pub fn accept_websocket(&mut self, stream: u32, protocol: Option<String>) -> RemoteResult<()> {
        self.head(
            stream,
            &ResponseHead {
                status: 101,
                headers: StreamHeaders::new(),
                protocol,
            },
        )
    }

    pub fn reject_websocket(&mut self, stream: u32, status: u16) -> RemoteResult<()> {
        self.head(
            stream,
            &ResponseHead {
                status,
                headers: StreamHeaders::new(),
                protocol: None,
            },
        )?;
        self.finish(stream)?;
        self.finished(stream);
        Ok(())
    }

    // Why: writes as much of `bytes` as credit allows and returns how much; the
    // host waits for credit for the rest.
    pub fn write(&mut self, stream: u32, bytes: &[u8]) -> RemoteResult<usize> {
        self.guard(stream)?;
        let mut at = 0;
        while at < bytes.len() {
            let length = self.take(stream, bytes.len() - at);
            if length == 0 {
                break;
            }
            self.push_data(stream, bytes[at..at + length].to_vec(), FrameFlags::NONE);
            at += length;
        }
        Ok(at)
    }

    // Why: the empty final frame costs nothing and ends this side of the stream.
    pub fn finish(&mut self, stream: u32) -> RemoteResult<()> {
        self.guard(stream)?;
        if let Some(state) = self.streams.get_mut(&stream) {
            state.sent_fin = true;
        }
        self.push_data(stream, Vec::new(), FrameFlags::FIN);
        self.settle(stream);
        Ok(())
    }

    // Why: the answering side is done; what the peer still sends is refused with
    // `no-error`, and the stream forgotten.
    pub fn finished(&mut self, stream: u32) {
        let Some(state) = self.streams.get(&stream) else {
            return;
        };
        if state.received_fin || state.failure.is_some() {
            return;
        }
        self.fail(stream, RemoteError::reset(stream, "no-error"));
        self.push_reset(stream, "no-error");
    }

    // Why: Ok(true) once every fragment is out; Ok(false) when the rest waits for
    // credit. One message at a time per stream.
    pub fn send_message(
        &mut self,
        stream: u32,
        message: &mut OutboundMessage,
    ) -> RemoteResult<bool> {
        let total = message.message().bytes().len();
        if total > MAX_WS_MESSAGE {
            return Err(RemoteError::reset(stream, "message-too-large"));
        }
        let text = if message.message().is_text() {
            FrameFlags::TEXT
        } else {
            FrameFlags::NONE
        };
        if total == 0 {
            self.guard(stream)?;
            if self.credit(stream) == 0 {
                return Ok(false);
            }
            self.take(stream, 1);
            self.push_data(stream, Vec::new(), text);
            return Ok(true);
        }
        while message.at() < total {
            self.guard(stream)?;
            let length = self.take(stream, total - message.at());
            if length == 0 {
                return Ok(false);
            }
            let end = message.at() + length;
            let more = if end < total {
                FrameFlags::MORE
            } else {
                FrameFlags::NONE
            };
            let payload = message.message().bytes()[message.at()..end].to_vec();
            self.push_data(stream, payload, text.with(more));
            message.advance(length);
        }
        Ok(true)
    }

    // Why: the reader took `cost` bytes; once half the window is taken it is
    // granted back to the peer.
    pub fn consumed(&mut self, stream: u32, cost: u32) {
        let Some(state) = self.streams.get_mut(&stream) else {
            return;
        };
        state.consumed += cost;
        if state.consumed < STREAM_WINDOW / 2 || state.received_fin || state.failure.is_some() {
            return;
        }
        let grant = state.consumed;
        state.consumed = 0;
        state.allowance += grant;
        let mut payload = vec![0u8; 4];
        write_u32(&mut payload, 0, grant);
        self.outgoing.push_back(Outgoing::new(
            FrameKind::Credit,
            stream,
            FrameFlags::NONE,
            payload,
        ));
    }
}
