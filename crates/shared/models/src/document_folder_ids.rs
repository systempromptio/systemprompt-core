//! The folder-id read core confers on a member.
//!
//! A member that declared the `document-folder-ids` conferral, and whose
//! declaration the operator accepted at admission, reads two answers about
//! the document folder tree: the id of the live root folder an owner holds
//! under a name, and the ids of a live folder and its live descendants. It
//! returns identifiers only, never a document, revision, content or grant.
//!
//! Trust level: the read runs with the instance's authority and makes no
//! access decision, so it can tell whether any user holds a root folder of a
//! given name. It is for member code acting for the instance, such as a job or
//! a brain capture filter scoped to a folder subtree, and must not answer a
//! person's request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_traits::BoxedSource;

/// Why a conferred folder-id read failed.
#[derive(Debug, thiserror::Error)]
pub enum DocumentFolderIdsError {
    #[error("the document folder tree could not be read")]
    Failed(#[source] BoxedSource),
}

/// Reads folder ids with the instance's authority; see the module docs.
///
/// `#[async_trait]` keeps the trait `dyn`-compatible: core's issuer hands
/// each member an `Arc<dyn DocumentFolderIds>`.
#[async_trait]
pub trait DocumentFolderIds: Send + Sync + std::fmt::Debug {
    async fn find_root(
        &self,
        owner: &UserId,
        name: &str,
    ) -> Result<Option<DocumentFolderId>, DocumentFolderIdsError>;

    async fn list_subtree(
        &self,
        folder: &DocumentFolderId,
    ) -> Result<Vec<DocumentFolderId>, DocumentFolderIdsError>;
}
