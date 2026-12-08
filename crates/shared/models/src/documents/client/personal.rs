//! A person's document events: the `document.*` events their own AG-UI
//! stream (`GET /api/v1/stream/agui`) carries, read as [`DocumentLiveEvent`]s.
//!
//! That stream is server-sent events with no `event:` name: each frame's
//! data is one AG-UI event as JSON. A document event is a `CUSTOM` event
//! whose `name` starts with [`PERSONAL_DOCUMENT_PREFIX`] and whose `value`
//! is the event's payload, decoded as the document's live channel decodes
//! it. Any other AG-UI event, a document event the decoder does not know and
//! a frame that is not an AG-UI event read as `None`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde_json::Value;

use super::DocumentLiveEvent;

pub const PERSONAL_DOCUMENT_PREFIX: &str = "document.";

const CUSTOM: &str = "CUSTOM";

#[derive(Deserialize)]
struct PersonalFrame {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    name: Option<String>,
    // JSON: the AG-UI custom value, free-form on the wire; decoded below by name.
    #[serde(default)]
    value: Option<Value>,
}

impl DocumentLiveEvent {
    #[must_use]
    pub fn from_personal_frame(data: &str) -> Option<Self> {
        let frame = serde_json::from_str::<PersonalFrame>(data).ok()?;
        if frame.kind != CUSTOM {
            return None;
        }
        let name = frame.name?;
        if !name.starts_with(PERSONAL_DOCUMENT_PREFIX) {
            return None;
        }
        let value = frame.value?.to_string();
        match Self::decode(&name, &value) {
            Self::Other => None,
            event => Some(event),
        }
    }
}
