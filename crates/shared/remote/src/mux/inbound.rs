//! Frames from the peer, routed to their streams.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::bytes::read_u32;
use crate::error::RemoteError;
use crate::frame::{Frame, FrameFlags, FrameKind};

use super::types::{
    InboundChunk, MAX_STREAMS, MuxEvent, OpenRequest, ResponseHead, STREAM_WINDOW, chunk_cost,
};
use super::{Mux, StreamState};

impl Mux {
    // Why: stream 0 belongs to the session; the peer routes it elsewhere.
    pub fn receive(&mut self, frame: Frame) {
        if frame.kind == FrameKind::Open {
            self.opened(&frame);
            return;
        }
        if !self.streams.contains_key(&frame.stream) {
            return;
        }
        match frame.kind {
            FrameKind::Reset => {
                let code =
                    String::from_utf8(frame.payload).unwrap_or_else(|_| "unknown".to_owned());
                self.peer_reset(frame.stream, &code);
            },
            FrameKind::Credit => self.credited(frame.stream, &frame.payload),
            FrameKind::Headers => self.headed(frame.stream, &frame.payload),
            FrameKind::Data => self.data(frame),
            _ => {},
        }
    }

    fn opened(&mut self, frame: &Frame) {
        let ours = frame.stream % 2 == self.next % 2;
        if ours || frame.stream == 0 || self.streams.contains_key(&frame.stream) {
            self.push_reset(frame.stream, "protocol");
            return;
        }
        if self.streams.len() >= MAX_STREAMS || !self.serving {
            self.push_reset(frame.stream, "refused");
            return;
        }
        let Ok(request) = serde_json::from_slice::<OpenRequest>(&frame.payload) else {
            self.push_reset(frame.stream, "protocol");
            return;
        };
        let mut state = StreamState::new(false);
        state.received_fin = frame.flags.contains(FrameFlags::FIN);
        self.streams.insert(frame.stream, state);
        self.events.push_back(MuxEvent::Opened {
            stream: frame.stream,
            request,
        });
        if frame.flags.contains(FrameFlags::FIN) {
            self.events.push_back(MuxEvent::Finished {
                stream: frame.stream,
            });
        }
    }

    // Why: a receiver only returns what it took, so credit never exceeds the
    // window.
    fn credited(&mut self, stream: u32, payload: &[u8]) {
        let grant = if payload.len() == 4 {
            read_u32(payload, 0).unwrap_or(0)
        } else {
            0
        };
        let Some(state) = self.streams.get_mut(&stream) else {
            return;
        };
        if grant == 0 || u64::from(state.credit) + u64::from(grant) > u64::from(STREAM_WINDOW) {
            self.reset(stream, "flow-control");
            return;
        }
        state.credit += grant;
        self.events.push_back(MuxEvent::Credit { stream });
    }

    fn headed(&mut self, stream: u32, payload: &[u8]) {
        let Ok(head) = serde_json::from_slice::<ResponseHead>(payload) else {
            self.reset(stream, "protocol");
            return;
        };
        let upgrade = self.streams.get(&stream).is_some_and(|state| state.upgrade);
        if upgrade && head.status != 101 {
            // Why: the desktop already finished and forgot the stream; only this side is
            // left to clean.
            self.fail(
                stream,
                RemoteError::reset(stream, format!("rejected:{}", head.status)),
            );
            return;
        }
        self.events.push_back(MuxEvent::Head { stream, head });
    }

    fn data(&mut self, frame: Frame) {
        let stream = frame.stream;
        let Some(state) = self.streams.get_mut(&stream) else {
            return;
        };
        if state.received_fin {
            return;
        }
        let cost = chunk_cost(frame.payload.len(), frame.flags);
        if cost > state.allowance {
            self.reset(stream, "flow-control");
            return;
        }
        state.allowance -= cost;
        let fin = frame.flags.contains(FrameFlags::FIN);
        if fin {
            state.received_fin = true;
        }
        if cost > 0 {
            let chunk = InboundChunk {
                payload: frame.payload,
                flags: frame.flags,
                cost,
            };
            self.events.push_back(MuxEvent::Data { stream, chunk });
        }
        if fin {
            self.events.push_back(MuxEvent::Finished { stream });
            self.settle(stream);
        }
    }

    // Why: a reset after the peer finished its side (`no-error` after a response)
    // stops only this side's sending.
    fn peer_reset(&mut self, stream: u32, code: &str) {
        let Some(state) = self.streams.get(&stream) else {
            return;
        };
        if !state.received_fin {
            self.fail(stream, RemoteError::reset(stream, code));
            return;
        }
        let error = state
            .failure
            .clone()
            .unwrap_or_else(|| RemoteError::reset(stream, code));
        self.events.push_back(MuxEvent::Failed {
            stream,
            error,
            keep_inbound: true,
        });
        self.streams.remove(&stream);
    }
}
