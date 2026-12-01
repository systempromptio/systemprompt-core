//! Upload session and part rows, and the request that opens a session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{ContentHash, DocumentUploadId, TraceId, UserId};
use systemprompt_models::documents::DocumentFormat;
use systemprompt_traits::StoredFileId;

use crate::documents::agents::DocumentActor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadStatus {
    Open,
    Completing,
    Completed,
    Refused,
    Aborted,
    Expired,
}

impl UploadStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Completing => "completing",
            Self::Completed => "completed",
            Self::Refused => "refused",
            Self::Aborted => "aborted",
            Self::Expired => "expired",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not an upload status")]
pub struct UnknownUploadStatus(pub String);

impl std::str::FromStr for UploadStatus {
    type Err = UnknownUploadStatus;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "open" => Ok(Self::Open),
            "completing" => Ok(Self::Completing),
            "completed" => Ok(Self::Completed),
            "refused" => Ok(Self::Refused),
            "aborted" => Ok(Self::Aborted),
            "expired" => Ok(Self::Expired),
            other => Err(UnknownUploadStatus(other.to_owned())),
        }
    }
}

impl std::fmt::Display for UploadStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadSession {
    pub id: DocumentUploadId,
    pub owner_user_id: UserId,
    pub file_name: String,
    pub declared_mime: String,
    pub declared_size: u64,
    pub declared_sha256: ContentHash,
    pub part_size: u64,
    pub status: UploadStatus,
    pub blob_sha256: Option<ContentHash>,
    pub detected_mime: Option<String>,
    pub checked_kind: Option<String>,
    pub refusal: Option<String>,
    pub trace_id: TraceId,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl UploadSession {
    #[must_use]
    pub fn etag(&self) -> Option<String> {
        self.blob_sha256.as_ref().map(|hash| format!("\"{hash}\""))
    }

    #[must_use]
    pub fn part_count(&self) -> u32 {
        part_count(self.declared_size, self.part_size)
    }

    #[must_use]
    pub fn expected_part_size(&self, part: u32) -> u64 {
        let before = u64::from(part.saturating_sub(1)).saturating_mul(self.part_size);
        self.declared_size
            .saturating_sub(before)
            .min(self.part_size)
    }
}

#[must_use]
pub fn part_count(size: u64, part_size: u64) -> u32 {
    u32::try_from(size.div_ceil(part_size.max(1))).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadPart {
    pub part_number: u32,
    pub size_bytes: u64,
    pub sha256: ContentHash,
    #[serde(skip)]
    pub storage_id: StoredFileId,
}

/// What a session counts against.
///
/// A `Save` writes an existing document and
/// is charged to that document's `owner`, not to the user who sent the
/// bytes, and only when its blob is new: a save of bytes the store already
/// holds costs nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Allowance {
    Session,
    OneShot,
    Save { owner: UserId },
}

impl Allowance {
    #[must_use]
    pub const fn one_shot(&self) -> bool {
        !matches!(self, Self::Session)
    }

    #[must_use]
    pub const fn charged_to<'a>(&'a self, uploader: &'a UserId) -> &'a UserId {
        match self {
            Self::Save { owner } => owner,
            Self::Session | Self::OneShot => uploader,
        }
    }

    #[must_use]
    pub const fn new_bytes_only(&self) -> bool {
        matches!(self, Self::Save { .. })
    }
}

/// Who opened an upload session, read from the request's signed credential.
///
/// A revision whose content is a blob an agent uploaded marks its document
/// as agent content, whoever lands it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadedBy {
    Person,
    Agent,
}

impl UploadedBy {
    #[must_use]
    pub const fn of(actor: &DocumentActor) -> Self {
        match actor {
            DocumentActor::Agent(_) => Self::Agent,
            DocumentActor::Human | DocumentActor::System { .. } => Self::Person,
        }
    }

    #[must_use]
    pub const fn is_agent(self) -> bool {
        matches!(self, Self::Agent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUpload {
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: ContentHash,
    pub uploaded_by: UploadedBy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadProgress {
    pub session: UploadSession,
    pub parts: Vec<UploadPart>,
}

impl UploadProgress {
    #[must_use]
    pub fn received_bytes(&self) -> u64 {
        self.parts.iter().map(|part| part.size_bytes).sum()
    }

    #[must_use]
    pub fn missing_parts(&self) -> Vec<u32> {
        (1..=self.session.part_count())
            .filter(|n| {
                !self.parts.iter().any(|part| {
                    part.part_number == *n && part.size_bytes == self.session.expected_part_size(*n)
                })
            })
            .collect()
    }
}

/// What a completed upload recorded about a blob: the MIME type it is
/// served as and the content check it passed (`zip`, `pdf`, `png`, `jpeg`,
/// `gif`, `webp`, `svg`, `text` or `opaque`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobOrigin {
    pub mime: String,
    pub checked_kind: Option<String>,
}

impl BlobOrigin {
    #[must_use]
    pub fn admits(&self, format: DocumentFormat) -> bool {
        let checked = self.checked_kind.as_deref();
        if format.is_file() {
            true
        } else if format.is_office() {
            checked == Some("zip")
        } else {
            checked == Some("text")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedUpload {
    pub session: UploadSession,
    pub blob: ContentHash,
    pub size_bytes: u64,
    pub detected_mime: String,
    pub checked_kind: String,
    pub deduplicated: bool,
}
