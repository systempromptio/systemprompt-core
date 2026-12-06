//! Logical streams over one session, as a state machine the host drives.
//!
//! HTTP request and response, fetch with a streamed body, and WebSocket
//! messages. Every stream has credit-based flow control per direction: a
//! sender writes at most [`STREAM_WINDOW`] bytes the receiver has not consumed
//! yet, and the receiver grants more as its reader takes them (the host calls
//! [`Mux::consumed`]). Frames to send queue in [`Mux::poll_outgoing`]; what
//! happened queues in [`Mux::poll_event`]. The phone opens odd stream ids, the
//! desktop even ones.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod inbound;
mod outbound;
mod types;

use std::collections::{HashMap, VecDeque};

pub use types::{
    InboundChunk, MAX_STREAMS, MAX_WS_MESSAGE, MessageAssembler, MuxEvent, OpenRequest,
    OutboundMessage, ResponseHead, STREAM_WINDOW, StreamHeaders, WsMessage, chunk_cost,
};

use crate::error::{RemoteError, RemoteResult};
use crate::frame::{FRAME_MAX_PAYLOAD, FrameFlags, FrameKind, Outgoing};

#[derive(Debug)]
struct StreamState {
    credit: u32,
    allowance: u32,
    consumed: u32,
    sent_fin: bool,
    received_fin: bool,
    failure: Option<RemoteError>,
    upgrade: bool,
}

impl StreamState {
    const fn new(upgrade: bool) -> Self {
        Self {
            credit: STREAM_WINDOW,
            allowance: STREAM_WINDOW,
            consumed: 0,
            sent_fin: false,
            received_fin: false,
            failure: None,
            upgrade,
        }
    }
}

/// The streams of one session and the frames and events they produce.
#[derive(Debug)]
pub struct Mux {
    next: u32,
    streams: HashMap<u32, StreamState>,
    serving: bool,
    closed: Option<RemoteError>,
    outgoing: VecDeque<Outgoing>,
    events: VecDeque<MuxEvent>,
}

impl Mux {
    pub fn new(initiator: bool) -> Self {
        Self {
            next: if initiator { 1 } else { 2 },
            streams: HashMap::new(),
            serving: false,
            closed: None,
            outgoing: VecDeque::new(),
            events: VecDeque::new(),
        }
    }

    pub fn open_count(&self) -> usize {
        self.streams.len()
    }

    pub fn is_open(&self, stream: u32) -> bool {
        self.streams.contains_key(&stream)
    }

    // Why: a side that serves nothing refuses every stream the peer opens.
    pub const fn serve(&mut self, serving: bool) {
        self.serving = serving;
    }

    pub fn poll_outgoing(&mut self) -> Option<Outgoing> {
        self.outgoing.pop_front()
    }

    pub fn poll_event(&mut self) -> Option<MuxEvent> {
        self.events.pop_front()
    }

    pub fn has_outgoing(&self) -> bool {
        !self.outgoing.is_empty()
    }

    // Why: `has_body` false sends the open with FIN, a request with no body.
    pub fn fetch(
        &mut self,
        method: &str,
        path: &str,
        headers: StreamHeaders,
        has_body: bool,
    ) -> RemoteResult<u32> {
        let request = OpenRequest::Http {
            method: method.to_owned(),
            path: path.to_owned(),
            headers,
        };
        self.start(&request, !has_body, false)
    }

    pub fn websocket(
        &mut self,
        path: &str,
        headers: StreamHeaders,
        protocols: Vec<String>,
    ) -> RemoteResult<u32> {
        let request = OpenRequest::Ws {
            path: path.to_owned(),
            headers,
            protocols,
        };
        self.start(&request, false, true)
    }

    // Why: the open request is checked before anything is registered or sent.
    fn start(&mut self, request: &OpenRequest, fin: bool, upgrade: bool) -> RemoteResult<u32> {
        if let Some(error) = &self.closed {
            return Err(error.clone());
        }
        // Why: discard-ok: a derived struct always serialises.
        let payload = serde_json::to_vec(request).unwrap_or_default();
        if payload.len() > FRAME_MAX_PAYLOAD {
            return Err(RemoteError::reset(0, "headers-too-large"));
        }
        let id = self.next;
        self.next += 2;
        let mut state = StreamState::new(upgrade);
        state.sent_fin = fin;
        self.streams.insert(id, state);
        let flags = if fin {
            FrameFlags::FIN
        } else {
            FrameFlags::NONE
        };
        self.outgoing
            .push_back(Outgoing::new(FrameKind::Open, id, flags, payload));
        Ok(id)
    }

    // Why: the session is gone for good; every stream fails with its reason.
    pub fn close(&mut self, error: &RemoteError) {
        self.closed = Some(error.clone());
        let mut ids: Vec<u32> = self.streams.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            self.fail(id, error.clone());
        }
    }

    pub fn reset(&mut self, stream: u32, code: &str) {
        let Some(state) = self.streams.get(&stream) else {
            return;
        };
        if state.failure.is_some() || (state.sent_fin && state.received_fin) {
            return;
        }
        self.fail(stream, RemoteError::reset(stream, code));
        self.push_reset(stream, code);
    }

    // Why: what the caller gives up on (an interrupted fetch or upgrade) leaves
    // nothing behind on either side.
    pub fn cancel(&mut self, stream: u32) {
        self.reset(stream, "cancel");
    }

    // Why: a handler that returns without finishing its side resets the stream.
    pub fn abandon(&mut self, stream: u32) {
        if self
            .streams
            .get(&stream)
            .is_some_and(|state| !state.sent_fin)
        {
            self.reset(stream, "error");
        }
    }

    fn push_reset(&mut self, stream: u32, code: &str) {
        let frame = Outgoing::new(
            FrameKind::Reset,
            stream,
            FrameFlags::NONE,
            code.as_bytes().to_vec(),
        );
        self.outgoing.push_back(frame);
    }

    fn fail(&mut self, stream: u32, error: RemoteError) {
        let Some(state) = self.streams.get_mut(&stream) else {
            return;
        };
        if state.failure.is_some() {
            return;
        }
        state.failure = Some(error.clone());
        self.events.push_back(MuxEvent::Failed {
            stream,
            error,
            keep_inbound: false,
        });
        self.streams.remove(&stream);
    }

    // Why: a stream both sides finished is forgotten.
    fn settle(&mut self, stream: u32) {
        if self
            .streams
            .get(&stream)
            .is_some_and(|state| state.sent_fin && state.received_fin)
        {
            self.streams.remove(&stream);
        }
    }
}
