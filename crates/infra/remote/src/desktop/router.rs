//! The desktop's relay demultiplexer: every phone's live channel and the new
//! ones under way.
//!
//! A phone's `seq 0` opens a new channel beside its live one, which carries on
//! until the new one authenticates; so a replayed first message cuts nothing
//! off. The newest channel receives the phone's envelopes and passes what it
//! cannot authenticate to the one before it, down to the live channel.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, VecDeque};

use systemprompt_remote_wire::ids::PeerId;
use systemprompt_remote_wire::relay::{ControlMessage, PresenceEvent};

use crate::channel::{ChannelLine, LineEnd, LineVerdict};
use crate::envelope::Envelope;
use crate::error::RemoteError;
use crate::relay::{RelayInbound, classify};

pub type LineId = u64;

/// Limits of the desktop's demultiplexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouterLimits {
    pub max_handshakes: usize,
    pub max_pending_per_phone: usize,
    pub queue_length: usize,
}

impl Default for RouterLimits {
    fn default() -> Self {
        Self {
            max_handshakes: 16,
            max_pending_per_phone: 4,
            queue_length: 8192,
        }
    }
}

/// What one relay message did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Routed {
    Presence { phone: PeerId, online: bool },
    Control(ControlMessage),
    // Why: a first message; the host starts a handshake on this new line.
    Opened { line: LineId, phone: PeerId },
    Queued { line: LineId },
    // Why: dropped at once, unread; the host fails the line's reader and the phone resumes on a
    // new channel.
    Overflowed { line: LineId },
    Ignored,
}

/// The next message of a line, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineTake {
    Message(Vec<u8>),
    Empty,
    Failed(RemoteError),
}

/// What a take did, with the lines below that received forwarded envelopes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub take: LineTake,
    pub woken: Vec<LineId>,
}

/// What an authenticated line replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Switched {
    pub replaced: Option<LineId>,
    pub moot: Vec<LineId>,
}

#[derive(Debug)]
pub(super) struct Line {
    pub(super) phone: PeerId,
    pub(super) channel: ChannelLine,
    pub(super) queue: VecDeque<Envelope>,
    pub(super) failed: Option<RemoteError>,
}

#[derive(Debug, Default)]
pub(crate) struct PhoneLines {
    pub(crate) live: Option<LineId>,
    pub(crate) pending: Vec<LineId>,
}

/// Every phone's channels on one desktop.
#[derive(Debug)]
pub struct DesktopRouter {
    id: PeerId,
    limits: RouterLimits,
    pub(super) phones: HashMap<PeerId, PhoneLines>,
    pub(super) lines: HashMap<LineId, Line>,
    next: LineId,
    pub(super) handshakes: usize,
}

impl DesktopRouter {
    pub fn new(id: PeerId, limits: RouterLimits) -> Self {
        Self {
            id,
            limits,
            phones: HashMap::new(),
            lines: HashMap::new(),
            next: 1,
            handshakes: 0,
        }
    }

    pub const fn id(&self) -> PeerId {
        self.id
    }

    pub const fn handshakes(&self) -> usize {
        self.handshakes
    }

    // Why: byte 0 first; relay control is not an envelope, and an unknown version
    // is ignored.
    pub fn route(&mut self, bytes: &[u8]) -> Routed {
        match classify(bytes) {
            RelayInbound::Presence(presence) if presence.to == self.id => Routed::Presence {
                phone: presence.phone,
                online: presence.event == PresenceEvent::Connected,
            },
            RelayInbound::Control(control) if control.to == self.id => {
                Routed::Control(control.message)
            },
            RelayInbound::Envelope(envelope) if envelope.to == self.id => self.envelope(envelope),
            _ => Routed::Ignored,
        }
    }

    fn envelope(&mut self, envelope: Envelope) -> Routed {
        let phone = envelope.from;
        if envelope.seq == 0 {
            let pending = self
                .phones
                .get(&phone)
                .map_or(0, |lines| lines.pending.len());
            if self.handshakes >= self.limits.max_handshakes
                || pending >= self.limits.max_pending_per_phone
            {
                return Routed::Ignored;
            }
            let line = self.next;
            self.next += 1;
            let channel = ChannelLine::new(self.id, phone, LineEnd::Desktop);
            let queue = VecDeque::from([envelope]);
            self.lines.insert(
                line,
                Line {
                    phone,
                    channel,
                    queue,
                    failed: None,
                },
            );
            self.phones.entry(phone).or_default().pending.push(line);
            self.handshakes += 1;
            return Routed::Opened { line, phone };
        }
        let target = self
            .phones
            .get(&phone)
            .and_then(|lines| lines.pending.last().copied().or(lines.live));
        let Some(line) = target else {
            return Routed::Ignored;
        };
        self.push(line, envelope)
            .map_or(Routed::Ignored, |overflowed| {
                if overflowed {
                    Routed::Overflowed { line }
                } else {
                    Routed::Queued { line }
                }
            })
    }

    // Why: Some(true) when the line's queue overflowed and it was failed.
    fn push(&mut self, line: LineId, envelope: Envelope) -> Option<bool> {
        let limit = self.limits.queue_length;
        let state = self.lines.get_mut(&line)?;
        if state.failed.is_some() {
            return Some(false);
        }
        if state.queue.len() >= limit {
            state.queue.clear();
            state.failed = Some(RemoteError::closed("overflow"));
            return Some(true);
        }
        state.queue.push_back(envelope);
        Some(false)
    }

    fn below(&self, line: LineId) -> Option<LineId> {
        let state = self.lines.get(&line)?;
        let lines = self.phones.get(&state.phone)?;
        match lines
            .pending
            .iter()
            .position(|candidate| *candidate == line)
        {
            Some(index) if index > 0 => lines.pending.get(index - 1).copied(),
            Some(_) => lines.live,
            None => None,
        }
    }

    pub(super) fn forward(&mut self, line: LineId, envelope: Envelope, woken: &mut Vec<LineId>) {
        if let Some(below) = self.below(line)
            && self.push(below, envelope).is_some()
        {
            woken.push(below);
        }
    }

    pub fn take(&mut self, line: LineId) -> Taken {
        let mut woken = Vec::new();
        loop {
            let Some(state) = self.lines.get_mut(&line) else {
                return Taken {
                    take: LineTake::Failed(RemoteError::closed("gone")),
                    woken,
                };
            };
            if let Some(error) = &state.failed {
                return Taken {
                    take: LineTake::Failed(error.clone()),
                    woken,
                };
            }
            let Some(envelope) = state.queue.pop_front() else {
                return Taken {
                    take: LineTake::Empty,
                    woken,
                };
            };
            match state.channel.accept(envelope) {
                LineVerdict::Deliver(ciphertext) => {
                    return Taken {
                        take: LineTake::Message(ciphertext),
                        woken,
                    };
                },
                LineVerdict::Fail(error) => {
                    return Taken {
                        take: LineTake::Failed(error),
                        woken,
                    };
                },
                LineVerdict::Forward(envelope) => self.forward(line, envelope, &mut woken),
                LineVerdict::Skip => {},
            }
        }
    }
}
