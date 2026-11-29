//! The composer: the text about to be sent, which typed and dictated text
//! both land in, and the attachments going with it.
//!
//! Dictated text is plain text the platform's recogniser supplied; it is
//! sent only when the user sends, and no audio ever reaches the instance. It
//! joins the text already composed with one space between words.
//!
//! An attachment is checked against the instance's limits before any upload
//! starts; one outside them is refused with the limit it broke. One inside
//! them is uploaded part by part through the instance's upload routes, and
//! only a completed upload is referenced by a sent message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use systemprompt_client::LimitRefusal;
use systemprompt_identifiers::DocumentUploadId;

use crate::client::core::Fault;

/// What is known of an attached file: its name, type, size and SHA-256
/// (lower-case hex), the last two computed from its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentSpec {
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
}

/// A file the platform hands over to attach: its name, type and content.
#[derive(Clone, PartialEq, Eq)]
pub struct AttachmentFile {
    pub name: String,
    pub mime: String,
    pub content: Vec<u8>,
}

impl fmt::Debug for AttachmentFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AttachmentFile")
            .field("name", &self.name)
            .field("mime", &self.mime)
            .field("bytes", &self.content.len())
            .finish()
    }
}

/// Where one attachment's upload is. `Uploading` counts the bytes the
/// instance has stored of the spec's `size`; `Uploaded` is a completed
/// upload, the only state a sent message references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentState {
    Opening,
    Uploading {
        upload_id: DocumentUploadId,
        sent_bytes: u64,
    },
    Uploaded {
        upload_id: DocumentUploadId,
        blob_ref: String,
    },
    Refused(LimitRefusal),
    Failed(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub(crate) key: u64,
    pub spec: AttachmentSpec,
    pub state: AttachmentState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composer {
    pub text: String,
    pub dictated: bool,
    pub attachments: Vec<Attachment>,
}

impl Composer {
    /// The completed uploads, in the order they were attached.
    #[must_use]
    pub fn upload_ids(&self) -> Vec<DocumentUploadId> {
        self.attachments
            .iter()
            .filter_map(|attachment| match &attachment.state {
                AttachmentState::Uploaded { upload_id, .. } => Some(upload_id.clone()),
                AttachmentState::Opening
                | AttachmentState::Uploading { .. }
                | AttachmentState::Refused(_)
                | AttachmentState::Failed(_) => None,
            })
            .collect()
    }

    /// The specs of the completed uploads, as a sent message records them.
    #[must_use]
    pub fn uploaded(&self) -> Vec<AttachmentSpec> {
        self.attachments
            .iter()
            .filter(|attachment| matches!(attachment.state, AttachmentState::Uploaded { .. }))
            .map(|attachment| attachment.spec.clone())
            .collect()
    }

    /// An attachment is still being opened or uploaded.
    #[must_use]
    pub fn uploading(&self) -> bool {
        self.attachments.iter().any(|attachment| {
            matches!(
                attachment.state,
                AttachmentState::Opening | AttachmentState::Uploading { .. }
            )
        })
    }

    /// An attachment the instance refused or whose upload failed: it must
    /// be removed before the composer sends.
    #[must_use]
    pub fn unsent(&self) -> bool {
        self.attachments.iter().any(|attachment| {
            matches!(
                attachment.state,
                AttachmentState::Refused(_) | AttachmentState::Failed(_)
            )
        })
    }

    /// Appends recognised speech, with one space between it and the text
    /// already composed unless either side already separates them.
    pub fn dictate(&mut self, spoken: &str) {
        let spoken = spoken.trim();
        if spoken.is_empty() {
            return;
        }
        let separated = self.text.is_empty()
            || self.text.ends_with(char::is_whitespace)
            || spoken.starts_with(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | ')'));
        if !separated {
            self.text.push(' ');
        }
        self.text.push_str(spoken);
        self.dictated = true;
    }
}
