//! Where a notification opens: the session, held call or document its
//! subjects name.
//!
//! `GET` [`crate::ApiPaths::NOTIFICATION_TARGET_ROUTE`] answers the
//! [`NotificationTarget`] of one of the caller's notifications, so an app
//! opened from a push, which carries only the notification id, goes straight
//! to what the notification is about. A notification whose subjects name
//! none of these has no target and is answered `404` with
//! [`NO_TARGET_ERROR_KEY`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{CallId, ContextId, DocumentId};

use super::subject::SubjectRef;

/// The subject kind naming a held call; its id is the call id.
pub const APPROVAL_SUBJECT: &str = "approval";
/// The subject kind naming a session; its id is the context id.
pub const SESSION_SUBJECT: &str = "session";
/// The subject kind naming a document; its id is the document id.
pub const DOCUMENT_SUBJECT: &str = "document";
/// The error key of a notification that names nothing to open.
pub const NO_TARGET_ERROR_KEY: &str = "notification_has_no_target";

/// What a notification opens. A held call names its session too, so the
/// app can show the call inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NotificationTarget {
    Approval {
        call_id: CallId,
        context_id: ContextId,
    },
    Session {
        context_id: ContextId,
    },
    Document {
        document_id: DocumentId,
    },
}

impl NotificationTarget {
    /// The target `subjects` name: a held call with its session first, then
    /// a session, then a document. A subject whose id is not a valid id of
    /// its kind names nothing.
    #[must_use]
    pub fn of(subjects: &[SubjectRef]) -> Option<Self> {
        let id_of = |kind: &str| {
            subjects
                .iter()
                .find(|subject| subject.kind == kind)
                .map(|subject| subject.id.as_str())
        };
        let context = id_of(SESSION_SUBJECT).and_then(|id| ContextId::try_new(id).ok());
        if let (Some(call), Some(context_id)) = (
            id_of(APPROVAL_SUBJECT).and_then(|id| CallId::try_new(id).ok()),
            context.clone(),
        ) {
            return Some(Self::Approval {
                call_id: call,
                context_id,
            });
        }
        if let Some(context_id) = context {
            return Some(Self::Session { context_id });
        }
        id_of(DOCUMENT_SUBJECT)
            .and_then(|id| DocumentId::try_new(id).ok())
            .map(|document_id| Self::Document { document_id })
    }
}
