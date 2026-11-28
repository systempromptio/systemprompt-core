//! What a device uploads of a local session's log, and the instance's
//! acknowledgement.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::event::{SessionCursor, SessionEvent};

/// A run of consecutive events of one local session.
///
/// The device that runs the session uploads it to `POST`
/// [`crate::ApiPaths::BRIDGE_SESSION_EVENTS_ROUTE`], whose `{context_id}`
/// names the session; the body does not repeat it. A device publishes only
/// its own sessions.
///
/// A device-reported session's log is the device's alone, in its own
/// numbering: the instance appends to a session's log only when it runs the
/// session (instance provenance). When a held call of a device-reported
/// session is decided, the instance queues [`super::DeviceControl::Decided`]
/// for the device and writes no event; the device publishes the
/// `approval_requested` and `approval_decided` events itself.
///
/// Upload is in order and idempotent: events at or below the instance's
/// acknowledged cursor are already recorded and are skipped, so a batch
/// resent after a disconnect records nothing twice. A batch whose first
/// event is past `acknowledged + 1` leaves a gap and is refused.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishBatch {
    pub events: Vec<SessionEvent>,
}

/// The instance's answer to a [`PublishBatch`]: the highest cursor it holds
/// for the session, from which the device continues. `None` means it holds
/// nothing yet and the device starts from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishAck {
    pub acknowledged: Option<SessionCursor>,
}
