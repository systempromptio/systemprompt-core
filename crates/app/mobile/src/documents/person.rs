//! The person's document edits, sent as the person through the held UI
//! session and never with the device's credential.
//!
//! An edit is a content commit over a base revision, a proposal accepted or
//! rejected, a share, a trash or a move; or one of a document's outside
//! sharing calls (see [`super::person_share`]): its public links and invites
//! read, a public link made or revoked, an invite sent or revoked, a grant
//! revoked, or the document handed to another owner. The reads are sent as
//! the person too, since the instance answers outside sharing to the person
//! alone.
//!
//! [`App::person_edit`] builds the edit's request (method, path under
//! `/api/v1/documents`, body and the base revision a commit names as
//! `If-Match`) and hands it to the device crate's `PersonHold::call`, the
//! only sender of the UI-session token, which refuses a path outside the
//! person routes before it reads the token, renews the token, and ends the
//! session after a second refusal of its token. A `401` asking for a more
//! recent sign-in comes back as [`PersonEditAnswer::step_up`] with the
//! session still held, for the host to offer the sign-in again. With no held
//! session the edit is refused [`MobileError::PersonAbsent`] and nothing is
//! sent: the caller answers it as withheld and asks for a browser sign-in.
//! The instance's answer comes back as it was sent (status, media type, body),
//! for the host to read with the parsers it already has.
//! [`App::has_person_session`] says whether an edit can be sent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_device::accounts::{
    PersonAnswer, PersonBody, PersonHold, PersonRequest, PersonStepUp,
};
use systemprompt_identifiers::{
    DocumentFolderId, DocumentId, DocumentInviteId, DocumentProposalId, DocumentRevisionId,
    PublicLinkId, UserId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::documents::client::{
    MoveTarget, ReviewNote, ShareRequest, UpdateDocumentRequest,
};

use super::person_share;
use crate::app::App;
use crate::error::MobileError;
use crate::runtime;
use crate::session::PersonSessionState;

const JSON: &str = "application/json";

#[derive(Debug, thiserror::Error)]
#[error("a sharing call reached the edit builder")]
struct NotAnEdit;

/// An edit the phone sends as the person.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PersonEdit {
    CommitContent {
        document: DocumentId,
        base: DocumentRevisionId,
        content_type: String,
        content: Vec<u8>,
    },
    AcceptProposal {
        document: DocumentId,
        proposal: DocumentProposalId,
        note: Option<String>,
    },
    RejectProposal {
        document: DocumentId,
        proposal: DocumentProposalId,
        note: Option<String>,
    },
    Share {
        document: DocumentId,
        subject_kind: String,
        subject_value: String,
        level: AccessLevel,
    },
    Trash {
        document: DocumentId,
    },
    Move {
        document: DocumentId,
        folder: Option<DocumentFolderId>,
    },
    ListPublicLinks {
        document: DocumentId,
    },
    ListInvites {
        document: DocumentId,
    },
    CreatePublicLink {
        document: DocumentId,
        password: Option<String>,
        days: Option<u32>,
    },
    RevokePublicLink {
        document: DocumentId,
        link: PublicLinkId,
    },
    Invite {
        document: DocumentId,
        email: String,
        level: AccessLevel,
        days: Option<u32>,
    },
    RevokeInvite {
        document: DocumentId,
        invite: DocumentInviteId,
    },
    RevokeGrant {
        document: DocumentId,
        grant_id: String,
    },
    Transfer {
        document: DocumentId,
        to: UserId,
    },
}

/// What the instance answered a person edit, and whether it asked for a more
/// recent sign-in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonEditAnswer {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    pub step_up: Option<PersonEditStepUp>,
}

/// The instance's refusal of an edit until the person signs in again, with
/// the oldest sign-in age in seconds it accepts when it named one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PersonEditStepUp {
    pub max_age_secs: Option<u64>,
}

impl From<PersonStepUp> for PersonEditStepUp {
    fn from(step_up: PersonStepUp) -> Self {
        Self {
            max_age_secs: step_up.max_age_secs,
        }
    }
}

impl From<PersonAnswer> for PersonEditAnswer {
    fn from(answer: PersonAnswer) -> Self {
        Self {
            status: answer.status,
            content_type: answer.content_type,
            body: answer.body,
            step_up: answer.step_up.map(PersonEditStepUp::from),
        }
    }
}

impl PersonEdit {
    pub fn request(&self) -> Result<PersonRequest, MobileError> {
        if let Some(shared) = person_share::request(self) {
            return shared;
        }
        let request = match self {
            Self::CommitContent {
                document,
                base,
                content_type,
                content,
            } => PersonRequest {
                method: Method::PUT,
                path: document_path(document, &["content"]),
                body: Some(PersonBody {
                    content_type: content_type.clone(),
                    bytes: content.clone(),
                }),
                if_match: Some(base.clone()),
            },
            Self::AcceptProposal {
                document,
                proposal,
                note,
            } => review(document, proposal, "accept", note.as_deref())?,
            Self::RejectProposal {
                document,
                proposal,
                note,
            } => review(document, proposal, "reject", note.as_deref())?,
            Self::Share {
                document,
                subject_kind,
                subject_value,
                level,
            } => PersonRequest {
                method: Method::POST,
                path: document_path(document, &["grants"]),
                body: Some(json(&ShareRequest {
                    subject_kind: subject_kind.clone(),
                    subject_value: subject_value.clone(),
                    level: level.as_str().to_owned(),
                })?),
                if_match: None,
            },
            Self::Trash { document } => PersonRequest {
                method: Method::DELETE,
                path: document_path(document, &[]),
                body: None,
                if_match: None,
            },
            Self::Move { document, folder } => PersonRequest {
                method: Method::PATCH,
                path: document_path(document, &[]),
                body: Some(json(&UpdateDocumentRequest {
                    name: None,
                    folder_id: Some(MoveTarget::of(folder.as_ref())),
                })?),
                if_match: None,
            },
            _ => return Err(MobileError::internal(&NotAnEdit)),
        };
        Ok(request)
    }
}

fn review(
    document: &DocumentId,
    proposal: &DocumentProposalId,
    verb: &str,
    note: Option<&str>,
) -> Result<PersonRequest, MobileError> {
    Ok(PersonRequest {
        method: Method::POST,
        path: document_path(document, &["proposals", proposal.as_str(), verb]),
        body: Some(json(&ReviewNote {
            note: note.map(str::to_owned),
        })?),
        if_match: None,
    })
}

pub(super) fn document_path(document: &DocumentId, rest: &[&str]) -> String {
    let mut path = format!("{}/{}", ApiPaths::DOCUMENTS, document.as_str());
    for segment in rest {
        path.push('/');
        path.push_str(segment);
    }
    path
}

pub(super) fn json(body: &impl serde::Serialize) -> Result<PersonBody, MobileError> {
    let bytes = serde_json::to_vec(body).map_err(|error| MobileError::internal(&error))?;
    Ok(PersonBody {
        content_type: JSON.to_owned(),
        bytes,
    })
}

#[uniffi::export]
impl App {
    pub fn has_person_session(&self) -> bool {
        self.signed_in()
            .is_ok_and(|signed_in| signed_in.person_state() == PersonSessionState::Held)
    }

    pub async fn person_edit(&self, edit: PersonEdit) -> Result<PersonEditAnswer, MobileError> {
        let request = edit.request()?;
        let hold = self
            .signed_in()?
            .person()
            .filter(PersonHold::is_held)
            .ok_or(MobileError::PersonAbsent)?;
        runtime::run(async move {
            hold.call(&request)
                .await
                .map(PersonEditAnswer::from)
                .map_err(MobileError::from)
        })
        .await
    }
}
