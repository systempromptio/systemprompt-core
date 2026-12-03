//! Audit events of the relay and the mobile sign-in.
//!
//! `connect`, `disconnect`, `pair`, `revoke`, the pairing token's
//! creation, and the mobile sign-in's consent and sign-in. They carry ids,
//! kinds, counts and reasons only: never a token, a credential or a byte of
//! ciphertext.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;

use systemprompt_identifiers::UserId;

use crate::ids::{PairingId, PeerKind, RelayDeviceId};

/// What one tunnel carried before it closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionStats {
    pub envelopes_in: u64,
    pub envelopes_out: u64,
    pub duration_ms: u64,
}

/// One audited relay event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayAuditEvent {
    PairingCreated {
        user: UserId,
        pairing: PairingId,
    },
    Pair {
        user: UserId,
        pairing: PairingId,
        device: RelayDeviceId,
    },
    Connect {
        user: UserId,
        device: RelayDeviceId,
        kind: PeerKind,
    },
    Disconnect {
        user: UserId,
        device: RelayDeviceId,
        kind: PeerKind,
        reason: &'static str,
        stats: ConnectionStats,
    },
    Revoke {
        user: UserId,
        device: RelayDeviceId,
    },
    MobileConsent {
        user: UserId,
        approved: bool,
    },
    MobileSignIn {
        user: UserId,
        device: RelayDeviceId,
    },
}

impl RelayAuditEvent {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::PairingCreated { .. } => "pairing_created",
            Self::Pair { .. } => "pair",
            Self::Connect { .. } => "connect",
            Self::Disconnect { .. } => "disconnect",
            Self::Revoke { .. } => "revoke",
            Self::MobileConsent { .. } => "mobile_consent",
            Self::MobileSignIn { .. } => "mobile_sign_in",
        }
    }

    #[must_use]
    pub const fn user(&self) -> &UserId {
        match self {
            Self::PairingCreated { user, .. }
            | Self::Pair { user, .. }
            | Self::Connect { user, .. }
            | Self::Disconnect { user, .. }
            | Self::Revoke { user, .. }
            | Self::MobileConsent { user, .. }
            | Self::MobileSignIn { user, .. } => user,
        }
    }

    #[must_use]
    pub const fn device(&self) -> Option<RelayDeviceId> {
        match self {
            Self::Pair { device, .. }
            | Self::Connect { device, .. }
            | Self::Disconnect { device, .. }
            | Self::Revoke { device, .. }
            | Self::MobileSignIn { device, .. } => Some(*device),
            Self::PairingCreated { .. } | Self::MobileConsent { .. } => None,
        }
    }

    #[must_use]
    pub const fn pairing(&self) -> Option<PairingId> {
        match self {
            Self::PairingCreated { pairing, .. } | Self::Pair { pairing, .. } => Some(*pairing),
            _ => None,
        }
    }

    #[must_use]
    pub const fn kind(&self) -> Option<PeerKind> {
        match self {
            Self::Connect { kind, .. } | Self::Disconnect { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    #[must_use]
    pub const fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Disconnect { reason, .. } => Some(reason),
            Self::MobileConsent { approved: true, .. } => Some("approved"),
            Self::MobileConsent {
                approved: false, ..
            } => Some("denied"),
            _ => None,
        }
    }

    #[must_use]
    pub const fn stats(&self) -> Option<ConnectionStats> {
        match self {
            Self::Disconnect { stats, .. } => Some(*stats),
            _ => None,
        }
    }
}

/// Where audit events go.
pub trait RelayAuditSink: Send + Sync + Debug {
    fn record(&self, event: &RelayAuditEvent);
}

/// Writes each event to the `systemprompt_relay::audit` tracing target,
/// which core's log pipeline stores.
#[derive(Debug, Clone, Copy, Default)]
pub struct TracingRelayAudit;

impl RelayAuditSink for TracingRelayAudit {
    fn record(&self, event: &RelayAuditEvent) {
        let stats = event.stats();
        tracing::info!(
            target: "systemprompt_relay::audit",
            event = event.name(),
            user_id = %event.user(),
            device_id = event.device().map(|device| device.to_string()),
            pairing_id = event.pairing().map(|pairing| pairing.to_string()),
            kind = event.kind().map(PeerKind::as_str),
            reason = event.reason(),
            envelopes_in = stats.map(|stats| stats.envelopes_in),
            envelopes_out = stats.map(|stats| stats.envelopes_out),
            duration_ms = stats.map(|stats| stats.duration_ms),
            "relay audit"
        );
    }
}
