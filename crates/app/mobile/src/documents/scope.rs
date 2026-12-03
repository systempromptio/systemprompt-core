//! [`DocumentScope`]: which set of documents the list shows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_models::documents::client::DriveScope;

/// Which documents the list shows: the caller's own, those shared with the
/// caller, the recent ones, or those one conversation touched.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DocumentScope {
    Mine,
    Shared,
    Recent,
    Conversation { context_id: ContextId },
}

impl From<DocumentScope> for DriveScope {
    fn from(scope: DocumentScope) -> Self {
        match scope {
            DocumentScope::Mine => Self::Mine,
            DocumentScope::Shared => Self::Shared,
            DocumentScope::Recent => Self::Recent,
            DocumentScope::Conversation { context_id } => Self::Context(context_id),
        }
    }
}

pub(super) fn shown(scope: &DriveScope) -> Option<DocumentScope> {
    match scope {
        DriveScope::Mine => Some(DocumentScope::Mine),
        DriveScope::Shared => Some(DocumentScope::Shared),
        DriveScope::Recent => Some(DocumentScope::Recent),
        DriveScope::Context(context_id) => Some(DocumentScope::Conversation {
            context_id: context_id.clone(),
        }),
        DriveScope::Folder => None,
    }
}
