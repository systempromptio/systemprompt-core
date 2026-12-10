//! What a session references: the artifacts, documents, records and other
//! things its tools made, changed or read and its owner sent beside a
//! message, as the session's log records them.
//!
//! A reference names a thing by an open `kind` and that kind's own `id`;
//! this crate enumerates no kinds. Three writers record them, none from free
//! text: a tool result that declares them (an MCP result under
//! [`REFERENCES_META_KEY`] of its `_meta`, any engine tool under
//! [`REFERENCES_STEP_KEY`] of its step metadata), an artifact the session
//! built or changed, and the [`ResourceRef`]s a person sent with a message.
//! Each is one `references_recorded` custom event, so the list a reader
//! holds is the fold of those events in log order ([`SessionReferences`]):
//! first seen first, one entry per `(kind, id)`, the strongest relation and
//! the latest stated title kept.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::AiToolCallId;

use super::control::ResourceRef;

pub const REFERENCES_META_KEY: &str = "io.systemprompt/references";
pub const REFERENCES_STEP_KEY: &str = "references";
pub const ARTIFACT_REFERENCE_KIND: &str = "artifact";
pub const MAX_DECLARED_REFERENCES: usize = 32;
pub const MAX_REFERENCE_KIND_LEN: usize = 64;
pub const MAX_REFERENCE_ID_LEN: usize = 256;
pub const MAX_REFERENCE_TITLE_LEN: usize = 256;

/// How a session touched a thing, weakest first: the person sent it beside a
/// message, a tool read it, a tool changed it, the session made it.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceRelation {
    Attached,
    #[default]
    Read,
    Changed,
    Made,
}

/// One thing a session references. A field this build does not know is
/// ignored; a declaration that states no relation is a read.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionReference {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub relation: ReferenceRelation,
}

fn kind_fits(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= MAX_REFERENCE_KIND_LEN
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
}

fn text_fits(text: &str, max: usize) -> bool {
    text.len() <= max && !text.chars().any(char::is_control)
}

impl SessionReference {
    #[must_use]
    pub fn admitted(self) -> Option<Self> {
        let fits = kind_fits(&self.kind)
            && !self.id.is_empty()
            && text_fits(&self.id, MAX_REFERENCE_ID_LEN)
            && text_fits(&self.title, MAX_REFERENCE_TITLE_LEN);
        fits.then_some(self)
    }

    #[must_use]
    pub fn attached(resource: &ResourceRef) -> Option<Self> {
        Self {
            kind: resource.kind.clone(),
            id: resource.id.clone(),
            title: resource.title.clone().unwrap_or_default(),
            relation: ReferenceRelation::Attached,
        }
        .admitted()
    }

    #[must_use]
    pub fn attached_all(context: &[ResourceRef]) -> Vec<Self> {
        context.iter().filter_map(Self::attached).collect()
    }

    // JSON: what a tool declared, a list of references as free-form JSON; an
    // entry that is not an admissible reference is dropped.
    #[must_use]
    pub fn declared(declared: Option<&Value>) -> Vec<Self> {
        let Some(Value::Array(entries)) = declared else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|entry| serde_json::from_value::<Self>(entry.clone()).ok())
            .filter_map(Self::admitted)
            .take(MAX_DECLARED_REFERENCES)
            .collect()
    }
}

/// References a session recorded at one point of its log. `tool_call_id`
/// names the tool call whose result declared them, when one did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferencesRecordedPayload {
    pub references: Vec<SessionReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<AiToolCallId>,
}

/// The fold of a session's `references_recorded` events, in log order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionReferences {
    entries: Vec<SessionReference>,
}

impl SessionReferences {
    pub fn record(&mut self, reference: SessionReference) {
        let held = self
            .entries
            .iter_mut()
            .find(|held| held.kind == reference.kind && held.id == reference.id);
        match held {
            Some(held) => {
                if !reference.title.is_empty() {
                    held.title = reference.title;
                }
                held.relation = held.relation.max(reference.relation);
            },
            None => self.entries.push(reference),
        }
    }

    pub fn record_all(&mut self, references: impl IntoIterator<Item = SessionReference>) {
        for reference in references {
            self.record(reference);
        }
    }

    #[must_use]
    pub fn as_slice(&self) -> &[SessionReference] {
        &self.entries
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<SessionReference> {
        self.entries
    }
}
