//! One repository per document store table, built once into
//! [`DocumentRepositories`] at the composition root.
//!
//! Visibility is decided in SQL: a listing or search returns a document when
//! the caller owns it, or when an unexpired grant on the document or on any
//! folder in its ancestor chain names one of the caller's subject pairs.
//!
//! Every query that feeds an authorization decision (the effective level,
//! the folder ancestor chain, the document a decision is taken on, listing
//! visibility) runs on the primary pool rather than the read replica:
//! revocation, trashing and ownership transfer write the primary, and a
//! lagging replica would keep granting access the caller no longer holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access_requests;
mod agent_batch;
mod agent_caps;
mod agent_content;
mod blob_holders;
mod blobs;
mod collab_owners;
mod collab_peers;
mod collab_snapshot;
mod collab_updates;
mod collab_web_presence;
mod documents;
mod edit_sessions;
mod feed;

mod comments;
mod comments_granting;
mod comments_write;
mod folder_inherit;
mod folder_listing;
mod folder_locks;
mod folder_move;
mod folder_paths;
mod folder_trash;
mod folder_tree;
mod folder_update;
mod folders;
mod grant_events;
mod grant_gains;
mod grant_levels;
mod grant_removals;
mod grant_row;
mod grants;
mod head;
mod invites;
mod listing;
mod listing_scopes;
mod listing_scopes_context;
mod listing_scopes_personal;
mod listing_scopes_root;
mod listing_scopes_shared;
mod locks;
mod media;
mod media_backfill;
mod node_ids;
mod path_changes;
mod presence;
mod proposal_settle;
mod proposals;
mod public_links;
mod purge;
mod reemit_scan;
mod revision_landing;
mod revisions;
mod rows;
mod text_index;
mod text_index_config;
mod text_query;
mod trash;
mod write_acks;

pub(crate) use purge::DOCUMENT_USER_PURGES;

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_database::DbPool;

pub use access_requests::DocumentAccessRequestRepository;
pub use agent_batch::FolderChain;
pub use agent_caps::{AgentFacts, AgentReadRecord, CapOverride};
pub use blob_holders::{BlobHolder, BlobHolders, HeldAmong};
pub use blobs::{DocumentBlobRepository, HashLock};
pub use collab_owners::OwnerClaim;
pub use collab_peers::{CollabAppend, LoggedAuthor, UpdateAuthor};
pub use collab_updates::{
    CollabBacklog, CollabUpdateRow, DocumentCollabRepository, SnapshotMark, StoredSnapshot,
};
pub use comments::DocumentCommentRepository;
pub use comments_write::CommentBodyEdit;
pub use documents::DocumentRepository;
pub use edit_sessions::{CheckpointClaim, CheckpointLease, DocumentEditSessionRepository};
pub use folder_listing::ChildFolderPage;
pub use folder_move::{FolderMoveOutcome, FolderRelocation};
pub use folder_tree::{SubtreeTrash, SubtreeTrashPlan};
pub use folder_update::{FolderUpdate, FolderUpdateOutcome};
pub use folders::DocumentFolderRepository;
pub use grant_events::DocumentGrantEventRepository;
pub use grants::DocumentGrantRepository;
pub use head::HeadMove;
pub use invites::DocumentInviteRepository;
pub(crate) use listing::like_pattern;
pub use listing_scopes_root::ROOT_LISTING_SQL;
pub use listing_scopes_shared::SHARED_LISTING_SQL;
pub use locks::DocumentLockRepository;
pub use media::DocumentMediaRepository;
pub use node_ids::DocumentNodeIdRepository;
pub use path_changes::{DocumentPathChange, PathMove, SubjectAccess};
pub use presence::DocumentPresenceRepository;
pub use proposals::DocumentProposalRepository;
pub use public_links::DocumentPublicLinkRepository;
pub use reemit_scan::HeadScan;
pub use revisions::DocumentRevisionRepository;
pub use text_index::{
    DocumentTextIndexRepository, SEARCH_CANDIDATES, SEARCH_QUERY_MAX_CHARS, SEARCH_TIMEOUT_MS,
    SearchPage, SearchQuery,
};
pub use write_acks::DocumentWriteAckRepository;

#[derive(Debug, Clone)]
pub struct DocumentRepositories {
    pub folders: Arc<DocumentFolderRepository>,
    pub documents: Arc<DocumentRepository>,
    pub revisions: Arc<DocumentRevisionRepository>,
    pub blobs: Arc<DocumentBlobRepository>,
    pub media: Arc<DocumentMediaRepository>,
    pub uploads: Arc<crate::uploads::DocumentUploadRepository>,
    pub grants: Arc<DocumentGrantRepository>,
    pub grant_events: Arc<DocumentGrantEventRepository>,
    pub access_requests: Arc<DocumentAccessRequestRepository>,
    pub locks: Arc<DocumentLockRepository>,
    pub presence: Arc<DocumentPresenceRepository>,
    pub edit_sessions: Arc<DocumentEditSessionRepository>,
    pub text_index: Arc<DocumentTextIndexRepository>,
    pub collab: Arc<DocumentCollabRepository>,
    pub node_ids: Arc<DocumentNodeIdRepository>,
    pub write_acks: Arc<DocumentWriteAckRepository>,
    pub comments: Arc<DocumentCommentRepository>,
    pub proposals: Arc<DocumentProposalRepository>,
    pub public_links: Arc<DocumentPublicLinkRepository>,
    pub invites: Arc<DocumentInviteRepository>,
}

impl DocumentRepositories {
    pub fn new(db: &DbPool, holders: Arc<BlobHolders>) -> Self {
        Self {
            folders: Arc::new(DocumentFolderRepository::new(db)),
            documents: Arc::new(DocumentRepository::new(db)),
            revisions: Arc::new(DocumentRevisionRepository::new(db)),
            blobs: Arc::new(DocumentBlobRepository::new(db, holders)),
            media: Arc::new(DocumentMediaRepository::new(db)),
            uploads: Arc::new(crate::uploads::DocumentUploadRepository::new(db)),
            grants: Arc::new(DocumentGrantRepository::new(db)),
            grant_events: Arc::new(DocumentGrantEventRepository::new(db)),
            access_requests: Arc::new(DocumentAccessRequestRepository::new(db)),
            locks: Arc::new(DocumentLockRepository::new(db)),
            presence: Arc::new(DocumentPresenceRepository::new(db)),
            edit_sessions: Arc::new(DocumentEditSessionRepository::new(db)),
            text_index: Arc::new(DocumentTextIndexRepository::new(db)),
            collab: Arc::new(DocumentCollabRepository::new(db)),
            node_ids: Arc::new(DocumentNodeIdRepository::new(db)),
            write_acks: Arc::new(DocumentWriteAckRepository::new(db)),
            comments: Arc::new(DocumentCommentRepository::new(db)),
            proposals: Arc::new(DocumentProposalRepository::new(db)),
            public_links: Arc::new(DocumentPublicLinkRepository::new(db)),
            invites: Arc::new(DocumentInviteRepository::new(db)),
        }
    }
}

#[derive(Debug, Clone)]
struct Pools {
    read: Arc<PgPool>,
    write: Arc<PgPool>,
}

impl Pools {
    fn new(db: &DbPool) -> Self {
        Self {
            read: db.pool(),
            write: db.write_pool(),
        }
    }

    fn authz(&self) -> &PgPool {
        &self.write
    }
}
