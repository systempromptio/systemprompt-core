//! [`PublishState`]: where a session's upload stands, as a client reads it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::ingest::PublishRefusal;

/// Where a local session's upload to the instance stands.
///
/// `Offline` means the last attempt could not reach the instance and the
/// publisher is retrying; the session runs on and its events wait in the
/// journal. `Refused` means the instance answered and would not take the
/// upload; it is retried on the publisher's slowest interval, since only a
/// change on the instance clears it. `unacknowledged` counts the events the
/// journal still holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PublishState {
    Synced,
    Pending {
        unacknowledged: usize,
    },
    Offline {
        unacknowledged: usize,
    },
    Refused {
        unacknowledged: usize,
        reason: PublishRefusal,
    },
}

impl PublishState {
    #[must_use]
    pub const fn unacknowledged(&self) -> usize {
        match self {
            Self::Synced => 0,
            Self::Pending { unacknowledged }
            | Self::Offline { unacknowledged }
            | Self::Refused { unacknowledged, .. } => *unacknowledged,
        }
    }

    #[must_use]
    pub const fn is_offline(&self) -> bool {
        matches!(self, Self::Offline { .. })
    }

    pub(super) const fn with_unacknowledged(&self, count: usize) -> Self {
        match self {
            Self::Offline { .. } => Self::Offline {
                unacknowledged: count,
            },
            Self::Refused { reason, .. } => Self::Refused {
                unacknowledged: count,
                reason: *reason,
            },
            Self::Synced | Self::Pending { .. } if count == 0 => Self::Synced,
            Self::Synced | Self::Pending { .. } => Self::Pending {
                unacknowledged: count,
            },
        }
    }
}
