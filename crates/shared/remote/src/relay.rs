//! How a desktop reads one relay message: an envelope, presence, a control
//! message, or nothing it knows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_remote_wire::relay::{Presence, RelayControl, RelayMessageKind, message_kind};

use crate::envelope::Envelope;

/// One relay message, classified the way a desktop reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayInbound {
    Envelope(Envelope),
    Presence(Presence),
    Control(RelayControl),
    Ignored,
}

// Why: byte 0 first; presence when it decodes as presence, otherwise a control
// message, anything else ignored.
pub fn classify(bytes: &[u8]) -> RelayInbound {
    match message_kind(bytes) {
        RelayMessageKind::Envelope => {
            Envelope::decode(bytes).map_or(RelayInbound::Ignored, RelayInbound::Envelope)
        },
        RelayMessageKind::RelayControl => Presence::decode(bytes).map_or_else(
            || RelayControl::decode(bytes).map_or(RelayInbound::Ignored, RelayInbound::Control),
            RelayInbound::Presence,
        ),
        RelayMessageKind::Ignored => RelayInbound::Ignored,
    }
}
