//! The composer: the text about to be sent, which typed and dictated text
//! both land in, and the attachments going with it.
//!
//! Dictated text is plain text the platform's recogniser supplied; it is
//! sent only when the user sends, and no audio ever reaches the instance.
//! An attachment is checked against the instance's limits before any upload
//! starts; one outside them is refused with the limit it broke.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::LimitRefusal;
use systemprompt_identifiers::DocumentUploadId;

use crate::client::core::Fault;

/// What the platform knows of a file to attach: its name, type, size and
/// SHA-256 (lower-case hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentSpec {
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentState {
    /// Admitted by the limits; the upload is being opened.
    Opening,
    /// The instance opened the upload; the platform sends its parts.
    Opened { upload_id: DocumentUploadId },
    /// Refused before any request, with the limit that refused it.
    Refused(LimitRefusal),
    Failed(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub spec: AttachmentSpec,
    pub state: AttachmentState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composer {
    pub text: String,
    /// True when some of `text` came from dictation since the last send.
    pub dictated: bool,
    pub attachments: Vec<Attachment>,
}

impl Composer {
    /// The upload ids of every opened attachment, in the order attached.
    #[must_use]
    pub fn upload_ids(&self) -> Vec<DocumentUploadId> {
        self.attachments
            .iter()
            .filter_map(|attachment| match &attachment.state {
                AttachmentState::Opened { upload_id } => Some(upload_id.clone()),
                AttachmentState::Opening
                | AttachmentState::Refused(_)
                | AttachmentState::Failed(_) => None,
            })
            .collect()
    }

    /// Whether an attachment is still being opened.
    #[must_use]
    pub fn opening(&self) -> bool {
        self.attachments
            .iter()
            .any(|attachment| attachment.state == AttachmentState::Opening)
    }
}
