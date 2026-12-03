//! The phone's streams to the desktop: one `POST` per request and one
//! long `GET` the desktop's model events arrive on.
//!
//! A request is [`RemoteRequest`] JSON to [`REQUEST_PATH`], answered with a
//! [`RemoteAnswer`](crate::remote::RemoteAnswer). The events stream is
//! [`EVENTS_PATH`]; each line of its body is one [`PairedEvent`]. A body
//! larger than the stream's credit goes out as credit returns.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_remote::error::RemoteResult;
use systemprompt_remote::mux::{Mux, MuxEvent, StreamHeaders};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::faults::{answer, link_fault};
use crate::model::PairedEvent;
use crate::remote::link::{LinkEvent, LinkFault, RemoteAnswer, RemoteRequest};

pub const REQUEST_PATH: &str = "/v1/remote";
pub const EVENTS_PATH: &str = "/v1/events";

const OK: u16 = 200;
const LINE_END: u8 = b'\n';

pub(super) type Reply = oneshot::Sender<Result<RemoteAnswer, LinkFault>>;
pub(super) type EventSlot = Option<Result<LinkEvent, LinkFault>>;

#[derive(Debug)]
struct PendingRequest {
    reply: Reply,
    status: Option<u16>,
    body: Vec<u8>,
    unsent: Vec<u8>,
}

#[derive(Debug, Default)]
pub(super) struct PhoneStreams {
    calls: HashMap<u32, PendingRequest>,
    events: Option<u32>,
    unread: Vec<u8>,
}

fn json_headers() -> StreamHeaders {
    let mut headers = StreamHeaders::new();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    headers
}

impl PhoneStreams {
    pub(super) fn resumed(events: Option<u32>) -> Self {
        Self {
            events,
            ..Self::default()
        }
    }

    pub(super) const fn events(&self) -> Option<u32> {
        self.events
    }

    pub(super) fn open_events(&mut self, mux: &mut Mux) -> RemoteResult<()> {
        if self.events.is_some_and(|stream| mux.is_open(stream)) {
            return Ok(());
        }
        self.unread.clear();
        self.events = Some(mux.fetch("GET", EVENTS_PATH, StreamHeaders::new(), false)?);
        Ok(())
    }

    pub(super) fn call(&mut self, mux: &mut Mux, request: &RemoteRequest, reply: Reply) {
        // Why: discard-ok: a derived enum of strings always serialises.
        let body = serde_json::to_vec(request).unwrap_or_default();
        match mux.fetch("POST", REQUEST_PATH, json_headers(), true) {
            Ok(stream) => {
                let pending = PendingRequest {
                    reply,
                    status: None,
                    body: Vec::new(),
                    unsent: body,
                };
                self.calls.insert(stream, pending);
                self.write(mux, stream);
            },
            Err(error) => {
                // Why: discard-ok: the caller that gave up needs no answer.
                let _gone = reply.send(Err(link_fault(&error)));
            },
        }
    }

    fn write(&mut self, mux: &mut Mux, stream: u32) {
        let Some(pending) = self.calls.get_mut(&stream) else {
            return;
        };
        if pending.unsent.is_empty() {
            return;
        }
        let written = mux.write(stream, &pending.unsent).and_then(|written| {
            pending.unsent.drain(..written);
            if pending.unsent.is_empty() {
                mux.finish(stream)?;
            }
            Ok(())
        });
        if let Err(error) = written {
            self.settle(stream, Err(link_fault(&error)));
        }
    }

    fn settle(&mut self, stream: u32, outcome: Result<RemoteAnswer, LinkFault>) {
        if let Some(pending) = self.calls.remove(&stream) {
            // Why: discard-ok: the caller that gave up needs no answer.
            let _gone = pending.reply.send(outcome);
        }
    }

    // Why: every open request fails with the link; its stream is cancelled so a
    // late answer finds nothing.
    pub(super) fn fail_all(&mut self, mux: &mut Mux, fault: LinkFault) {
        let streams: Vec<u32> = self.calls.keys().copied().collect();
        for stream in streams {
            mux.cancel(stream);
            self.settle(stream, Err(fault));
        }
    }

    // Why: true when the events stream ended and must be opened again.
    pub(super) fn event(
        &mut self,
        mux: &mut Mux,
        event: MuxEvent,
        out: &UnboundedSender<EventSlot>,
    ) -> bool {
        match event {
            MuxEvent::Head { stream, head } if self.events == Some(stream) => {
                if head.status != OK {
                    self.events = None;
                    // Why: discard-ok: no listener left means no one to tell.
                    let _gone = out.send(Some(Err(LinkFault::Incompatible)));
                }
                false
            },
            MuxEvent::Head { stream, head } => {
                if let Some(pending) = self.calls.get_mut(&stream) {
                    pending.status = Some(head.status);
                }
                false
            },
            MuxEvent::Data { stream, chunk } => {
                mux.consumed(stream, chunk.cost);
                if self.events == Some(stream) {
                    self.lines(&chunk.payload, out);
                    return false;
                }
                if let Some(pending) = self.calls.get_mut(&stream) {
                    pending.body.extend_from_slice(&chunk.payload);
                }
                false
            },
            MuxEvent::Finished { stream } | MuxEvent::Failed { stream, .. }
                if self.events == Some(stream) =>
            {
                self.events = None;
                true
            },
            MuxEvent::Finished { stream } => {
                if let Some(pending) = self.calls.get(&stream) {
                    let outcome = answer(pending.status, &pending.body);
                    self.settle(stream, outcome);
                }
                false
            },
            MuxEvent::Failed { stream, error, .. } => {
                self.settle(stream, Err(link_fault(&error)));
                false
            },
            MuxEvent::Credit { stream } => {
                self.write(mux, stream);
                false
            },
            MuxEvent::Opened { .. } => false,
        }
    }

    fn lines(&mut self, payload: &[u8], out: &UnboundedSender<EventSlot>) {
        self.unread.extend_from_slice(payload);
        while let Some(end) = self.unread.iter().position(|byte| *byte == LINE_END) {
            let line: Vec<u8> = self.unread.drain(..=end).collect();
            if line.len() > 1 {
                model(&line[..line.len() - 1], out);
            }
        }
    }
}

fn model(line: &[u8], out: &UnboundedSender<EventSlot>) {
    match serde_json::from_slice::<PairedEvent>(line) {
        Ok(event) => {
            // Why: discard-ok: no listener left means no one to tell.
            let _gone = out.send(Some(Ok(LinkEvent::Model(Box::new(event)))));
        },
        Err(error) => tracing::debug!(%error, "a desktop event did not decode"),
    }
}
