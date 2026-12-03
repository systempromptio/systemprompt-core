//! The phone's connection to its paired desktop as a pure state machine:
//! pairing, connecting, connected, reconnecting with backoff, revoked.
//!
//! Close codes follow the relay: `4000` (the socket's lifetime) and `1012`
//! (shutdown) dial again at once, `4003` is a revoked device, anything else
//! backs off from one second to thirty. A paired desktop that answers under
//! another key, or no longer knows the phone, is `KeyChanged`: the phone
//! pairs again from a new code.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::link::LinkFault;

const LIFETIME: u16 = 4000;
const SHUTDOWN: u16 = 1012;
const REVOKED: u16 = 4003;
const FIRST_BACKOFF_MS: u32 = 1_000;
const MOST_BACKOFF_MS: u32 = 30_000;

/// Where the phone's link to its desktop stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RemotePhase {
    Unpaired,
    Pairing,
    Connecting,
    Connected,
    Reconnecting { attempt: u32, retry_in_ms: u32 },
    Revoked,
    KeyChanged,
    Refused { fault: LinkFault },
}

/// What happened to the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteSignal {
    PairStarted,
    ConnectStarted,
    Connected,
    Closed { code: u16 },
    Failed { fault: LinkFault },
    Unpaired,
}

/// The connection's state and its backoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteConnection {
    phase: RemotePhase,
    paired: bool,
    attempt: u32,
}

impl Default for RemoteConnection {
    fn default() -> Self {
        Self {
            phase: RemotePhase::Unpaired,
            paired: false,
            attempt: 0,
        }
    }
}

impl RemoteConnection {
    #[must_use]
    pub const fn paired() -> Self {
        Self {
            phase: RemotePhase::Connecting,
            paired: true,
            attempt: 0,
        }
    }

    #[must_use]
    pub const fn phase(&self) -> &RemotePhase {
        &self.phase
    }

    #[must_use]
    pub const fn is_paired(&self) -> bool {
        self.paired
    }

    #[must_use]
    pub const fn redial_in_ms(&self) -> Option<u32> {
        match self.phase {
            RemotePhase::Reconnecting { retry_in_ms, .. } => Some(retry_in_ms),
            _ => None,
        }
    }

    pub fn step(&mut self, signal: RemoteSignal) -> &RemotePhase {
        self.phase = match signal {
            RemoteSignal::PairStarted => RemotePhase::Pairing,
            RemoteSignal::ConnectStarted => RemotePhase::Connecting,
            RemoteSignal::Connected => {
                self.paired = true;
                self.attempt = 0;
                RemotePhase::Connected
            },
            RemoteSignal::Closed { code: REVOKED } => self.revoke(),
            RemoteSignal::Closed {
                code: LIFETIME | SHUTDOWN,
            } => self.redial(true),
            RemoteSignal::Closed { .. } => self.redial(false),
            RemoteSignal::Failed { fault } => self.failed(fault),
            RemoteSignal::Unpaired => {
                *self = Self::default();
                RemotePhase::Unpaired
            },
        };
        &self.phase
    }

    const fn revoke(&mut self) -> RemotePhase {
        self.paired = false;
        RemotePhase::Revoked
    }

    fn failed(&mut self, fault: LinkFault) -> RemotePhase {
        match fault {
            LinkFault::Network
            | LinkFault::Closed { .. }
            | LinkFault::StreamReset
            | LinkFault::Relay { status: 500..=599 }
                if self.paired =>
            {
                self.redial(false)
            },
            LinkFault::Relay { status: 401 } if self.paired => self.revoke(),
            LinkFault::KeyMismatch if self.paired => {
                self.paired = false;
                RemotePhase::KeyChanged
            },
            fault => RemotePhase::Refused { fault },
        }
    }

    fn redial(&mut self, now: bool) -> RemotePhase {
        if !self.paired {
            return RemotePhase::Unpaired;
        }
        self.attempt = self.attempt.saturating_add(1);
        let retry_in_ms = if now { 0 } else { backoff(self.attempt) };
        RemotePhase::Reconnecting {
            attempt: self.attempt,
            retry_in_ms,
        }
    }
}

fn backoff(attempt: u32) -> u32 {
    let doubled = FIRST_BACKOFF_MS.saturating_mul(1u32 << attempt.saturating_sub(1).min(16));
    doubled.min(MOST_BACKOFF_MS)
}
