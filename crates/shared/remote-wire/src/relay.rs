//! What the relay itself writes to a desktop: presence and control messages.
//!
//! Both start with the reserved version `0xFF`, which no client can send.
//! Presence is `0xFF | to (16) | phone (16) | event`; a control message is
//! `0xFF | to (16) | UTF-8 JSON with a string t`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use crate::envelope::{ENVELOPE_VERSION, Envelope};
use crate::ids::{PEER_ID_LENGTH, PeerId};

pub const RELAY_CONTROL_VERSION: u8 = 0xff;
pub const PRESENCE_LENGTH: usize = 1 + PEER_ID_LENGTH + PEER_ID_LENGTH + 1;

/// What a relay message is, read from byte 0 before anything is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayMessageKind {
    Envelope,
    RelayControl,
    Ignored,
}

pub const fn message_kind(bytes: &[u8]) -> RelayMessageKind {
    match bytes.first() {
        Some(&ENVELOPE_VERSION) => RelayMessageKind::Envelope,
        Some(&RELAY_CONTROL_VERSION) => RelayMessageKind::RelayControl,
        _ => RelayMessageKind::Ignored,
    }
}

/// A phone of the same user attaching or going away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceEvent {
    Connected = 1,
    Disconnected = 2,
}

/// The relay's presence message to a desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Presence {
    pub to: PeerId,
    pub phone: PeerId,
    pub event: PresenceEvent,
}

impl Presence {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != PRESENCE_LENGTH || bytes[0] != RELAY_CONTROL_VERSION {
            return None;
        }
        let event = match bytes[33] {
            1 => PresenceEvent::Connected,
            2 => PresenceEvent::Disconnected,
            _ => return None,
        };
        Some(Self {
            to: PeerId::from_slice(&bytes[1..17])?,
            phone: PeerId::from_slice(&bytes[17..33])?,
            event,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = vec![0u8; PRESENCE_LENGTH];
        bytes[0] = RELAY_CONTROL_VERSION;
        bytes[1..17].copy_from_slice(self.to.as_bytes());
        bytes[17..33].copy_from_slice(self.phone.as_bytes());
        bytes[33] = match self.event {
            PresenceEvent::Connected => 1,
            PresenceEvent::Disconnected => 2,
        };
        bytes
    }
}

/// A relay control hint's body: its kind in `t`, every other key kept as sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlMessage {
    pub t: String,
    // JSON: the relay may add keys this side does not know; they are kept, never dropped.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

impl ControlMessage {
    pub fn new(t: impl Into<String>) -> Self {
        Self {
            t: t.into(),
            rest: serde_json::Map::new(),
        }
    }
}

/// A relay control message that is not presence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayControl {
    pub to: PeerId,
    pub message: ControlMessage,
}

impl RelayControl {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.first() != Some(&RELAY_CONTROL_VERSION) || bytes.len() <= 1 + PEER_ID_LENGTH {
            return None;
        }
        let body = std::str::from_utf8(&bytes[1 + PEER_ID_LENGTH..]).ok()?;
        let message: ControlMessage = serde_json::from_str(body).ok()?;
        Some(Self {
            to: PeerId::from_slice(&bytes[1..=PEER_ID_LENGTH])?,
            message,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        // Why: discard-ok: a string-keyed JSON map always serialises.
        let body = serde_json::to_vec(&self.message).unwrap_or_default();
        let mut bytes = Vec::with_capacity(1 + PEER_ID_LENGTH + body.len());
        bytes.push(RELAY_CONTROL_VERSION);
        bytes.extend_from_slice(self.to.as_bytes());
        bytes.extend_from_slice(&body);
        bytes
    }
}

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
