//! What a document is served as beside its JSON readings: its bytes in one of
//! the formats the instance serves, an HTML page of it, and what a structured
//! edit did.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::documents::DriveRevision;
use super::edits::{DriveLanded, DriveProposal, DriveProposed};

/// Which bytes of a document are asked for: as stored, as PDF, or exported
/// as Markdown or DOCX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentFormat {
    Stored,
    Pdf,
    Markdown,
    Docx,
}

#[must_use]
pub fn revision_of_etag(etag: &str) -> Option<String> {
    let tag = etag.trim().trim_start_matches("W/").trim_matches('"');
    (!tag.is_empty()).then(|| tag.to_owned())
}

/// A document's bytes in one of the formats the instance serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentBytes {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
    pub revision: Option<String>,
    pub sha256: Option<String>,
}

/// An HTML answer (`rendered` or `preview`): the page, the policy the instance
/// served it under, and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPage {
    pub html: String,
    pub content_security_policy: Option<String>,
    pub revision: Option<String>,
    pub sha256: Option<String>,
}

/// What a structured edit did: landed as a revision, or left as a proposal for
/// a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditOutcome {
    Landed(Box<DriveLanded>),
    Proposed(Box<DriveProposed>),
}

impl EditOutcome {
    #[must_use]
    pub const fn revision(&self) -> &DriveRevision {
        match self {
            Self::Landed(landed) => &landed.revision,
            Self::Proposed(proposed) => &proposed.revision,
        }
    }

    #[must_use]
    pub const fn proposal(&self) -> Option<&DriveProposal> {
        match self {
            Self::Landed(_) => None,
            Self::Proposed(proposed) => Some(&proposed.proposal),
        }
    }
}
