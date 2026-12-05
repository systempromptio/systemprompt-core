//! The envelopes of one channel between two peer ids.
//!
//! `seq` counts each direction from 0; once a message has authenticated on
//! the channel, a gap is a `Replay`. Until then the channel is unsettled:
//! envelopes of the channel it replaces can still arrive, and what it cannot
//! use goes to the live channel below it (desktop) or is skipped (phone).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_remote_wire::ids::PeerId;

use crate::envelope::Envelope;
use crate::error::RemoteError;

/// What a channel does with one envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineVerdict {
    Deliver(Vec<u8>),
    Forward(Envelope),
    Skip,
    Fail(RemoteError),
}

/// Which end a channel belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnd {
    Phone,
    Desktop,
}

/// One channel's sequence counters and settle state.
#[derive(Debug, Clone)]
pub struct ChannelLine {
    local: PeerId,
    remote: PeerId,
    end: LineEnd,
    sent: u32,
    received: u32,
    settled: bool,
    last: Option<Envelope>,
    rejected: Option<u32>,
}

impl ChannelLine {
    pub const fn new(local: PeerId, remote: PeerId, end: LineEnd) -> Self {
        Self {
            local,
            remote,
            end,
            sent: 0,
            received: 0,
            settled: false,
            last: None,
            rejected: None,
        }
    }

    pub const fn remote(&self) -> PeerId {
        self.remote
    }

    pub const fn is_settled(&self) -> bool {
        self.settled
    }

    pub const fn settle(&mut self) {
        self.settled = true;
    }

    // Why: the next envelope this side sends on the channel, numbered in order.
    pub fn seal(&mut self, ciphertext: Vec<u8>) -> Vec<u8> {
        let envelope = Envelope {
            to: self.remote,
            from: self.local,
            seq: self.sent,
            ciphertext,
        };
        self.sent += 1;
        envelope.encode()
    }

    pub fn accept(&mut self, envelope: Envelope) -> LineVerdict {
        if envelope.from != self.remote {
            return LineVerdict::Skip;
        }
        let phone = self.end == LineEnd::Phone;
        // Why: on the phone, the message after one that failed proves the failed one
        // was this channel's own (tampered).
        if !self.settled
            && phone
            && self
                .rejected
                .is_some_and(|rejected| envelope.seq == rejected + 1)
        {
            let expected = self.rejected.unwrap_or_default();
            return LineVerdict::Fail(RemoteError::Replay {
                expected,
                found: envelope.seq,
            });
        }
        if envelope.seq == self.received {
            self.received += 1;
            let ciphertext = envelope.ciphertext.clone();
            self.last = Some(envelope);
            return LineVerdict::Deliver(ciphertext);
        }
        if !self.settled {
            return if phone {
                LineVerdict::Skip
            } else {
                LineVerdict::Forward(envelope)
            };
        }
        // Why: a settled phone channel skips a desktop's stray answer to a first
        // message the relay replayed.
        if envelope.seq == 0 && phone {
            return LineVerdict::Skip;
        }
        LineVerdict::Fail(RemoteError::Replay {
            expected: self.received,
            found: envelope.seq,
        })
    }

    // Why: hands back the last message, which did not authenticate here; the
    // desktop forwards it below.
    pub fn reject(&mut self) -> Option<Envelope> {
        if self.settled {
            return None;
        }
        let last = self.last.take()?;
        self.received -= 1;
        self.rejected = Some(self.received);
        (self.end == LineEnd::Desktop).then_some(last)
    }
}
