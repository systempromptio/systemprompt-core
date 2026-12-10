//! Declaring what a tool result references.
//!
//! A typed tool output names the things it read, changed or made through
//! [`McpOutputSchema::references`](super::McpOutputSchema::references); the
//! response shaping writes them under
//! [`REFERENCES_META_KEY`](systemprompt_models::sessions::REFERENCES_META_KEY)
//! of the result's `_meta`, so the session records them without reading the
//! tool's prose. [`reference`] builds one entry and [`references_of`] a
//! listing's rows, held to the cap core admits per result.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Display;

pub use systemprompt_models::sessions::{
    MAX_DECLARED_REFERENCES, REFERENCES_META_KEY, ReferenceRelation, SessionReference,
};

/// One reference of `kind` to `id` under `title`. Core drops an entry that
/// does not fit its limits when it records the result.
#[must_use]
pub fn reference(
    kind: &str,
    id: impl Display,
    title: impl Into<String>,
    relation: ReferenceRelation,
) -> SessionReference {
    SessionReference {
        kind: kind.to_owned(),
        id: id.to_string(),
        title: title.into(),
        relation,
    }
}

/// The first [`MAX_DECLARED_REFERENCES`] rows of a listing, each read.
#[must_use]
pub fn references_of<'a, T: 'a, I, F>(rows: I, kind: &str, entry: F) -> Vec<SessionReference>
where
    I: IntoIterator<Item = &'a T>,
    F: Fn(&'a T) -> (String, String),
{
    rows.into_iter()
        .take(MAX_DECLARED_REFERENCES)
        .map(|row| {
            let (id, title) = entry(row);
            reference(kind, id, title, ReferenceRelation::Read)
        })
        .collect()
}
