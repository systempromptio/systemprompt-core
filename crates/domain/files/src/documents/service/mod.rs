//! [`DocumentService`]: folders, documents, the revision engine, locks,
//! presence, sharing, access requests, search and the bridge Drive feed.
//!
//! Every method authorizes through [`DocumentAccessService`] before it reads
//! or writes, and returns [`DocumentsError`](super::error::DocumentsError).
//! Codec work is CPU-bound and runs on the blocking pool.
//!
//! A commit lands by compare-and-swap on the document's head: a revision and
//! blob are written first, then the head moves only if it is still the
//! revision the commit started from. When a concurrent commit wins, the
//! loser gets [`CommitOutcome::Conflict`] and its revision row stays in the
//! document's history as a branch off the old head, keeping its blob
//! referenced; nothing is rolled back and no head ever points at it.
//!
//! An edit can instead be proposed: written as a revision off the head
//! chain and landed only when a reviewer accepts it (see `proposals` and
//! `proposal_review`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access_requests;
mod access_view;
mod acks;
mod agent_caps;
mod agent_rules;
mod apply;
mod brain_notice;
mod byte_diff;
mod comment_anchors;
mod comments;
mod comments_edit;
mod comments_export;
mod comments_reopen;
mod comments_resolve;
mod commit;
mod commit_build;
mod content;
mod document_moves;
mod documents;
mod drive;
mod drive_audience;
mod drive_blob;
mod drive_commit;
mod drive_feed;
mod drive_hint;
mod external;
mod external_invites;
mod external_open;
mod file_create;
mod first_revision;
mod folder_inherit;
mod folder_moves;
mod folder_update;
mod folders;
mod fragments;
mod grants;
mod grants_notice;
mod held_writes;
mod ingest;
mod landed;
mod landing;
mod landing_existing;
mod landing_ids;
mod landing_mentions;
mod lifecycle;
mod lifecycle_live;
mod limits;
mod listing;
mod live_edit;
mod live_ids;
mod live_ops;
mod live_read;
mod locks;
mod markdown_export;
mod media;
mod media_admission;
mod media_backfill;
mod media_read;
mod mentions;
mod name_conflicts;
mod node_ids;
mod notify;
mod ownership;
mod pdf;
#[cfg(feature = "pdf")]
mod pdf_render;
mod prepare;
mod proposal_body;
mod proposal_notice;
mod proposal_reads;
mod proposal_review;
mod proposals;
mod provenance;
mod publish;
mod reads;
mod reemit;
mod search_config;
mod suggested_write;
mod support;
mod types;
mod visibility;

use std::sync::Arc;

use systemprompt_extension::{DynBrainSink, DynNotificationSink};
use systemprompt_traits::BackgroundTasks;

pub use access_requests::{AccessDecision, AccessRequestInput, DecideRequest};
pub use access_view::{
    DocumentAccess, FolderAccess, InheritedGrant, MAX_GRANT_HISTORY, TargetAccess,
};
pub use agent_caps::{AgentCapTarget, AgentCapView};
pub use comments::{CommentRequest, ResolveCommentRequest};
pub use comments_edit::{DeleteCommentRequest, EditCommentRequest};
pub use comments_export::ExportedDocument;
pub use comments_reopen::ReopenCommentRequest;
pub use drive::parse_drive_cursor;
pub use drive_hint::DRIVE_HINT_INTERVAL;
pub use external::{CreatedPublicLink, PublicLinkRequest};
pub use external_invites::{CreatedInvite, InviteRequest};
pub use external_open::{
    MAX_FAILED_PASSWORDS, PASSWORD_WINDOW_MINUTES, PublicLinkOpen, PublicLinkRefusal,
};
pub use file_create::FileCreateRequest;
pub use folder_update::FolderUpdateRequest;
pub use grants::{MAX_SHARE_MESSAGE_BYTES, ShareRequest};
pub use lifecycle::{CopyRequest, FolderMove, UpdateRequest};
pub use live_ids::{with_live_ids_kept, with_live_model};
pub use live_ops::{LiveApplied, LiveEdit, LiveEditRequest, LiveOps};
pub use markdown_export::ExportedMarkdown;
pub use media::{AdmittedMedia, held_media_refs, refuse_unheld_media};
pub use media_read::media_validator;
pub use mentions::CommentOrigin;
pub use notify::MentionOption;
pub use ownership::TransferRequest;
pub use pdf::RenderedPdf;
pub use proposal_body::ProposeBodyRequest;
pub use proposal_reads::ProposalView;
pub use proposal_review::{Accepted, ReviewRequest};
pub use proposals::{EditModeRequest, ProposeRequest, Proposed};
pub use reemit::{ReemitError, ReemitReport, ReemitScope};
pub use search_config::SearchConfigError;
pub use suggested_write::ExternalWrite;
pub use types::{
    AcquireLockRequest, Author, CommentPolicy, CommitOutcome, CommitRequest, CommitWarning,
    CreateRequest, DocumentView, HistoryPage, ImportRequest, LandedCommit, ListFolderRequest,
    Listing, NewFolderRequest, SearchResult, StreamRequest, SubtreePage, SubtreeRequest,
};
pub use visibility::MAX_VISIBILITY_BATCH;

use super::access::DocumentAccessService;
use super::agents::{AgentRateLimiter, RewriteTracker};
use super::blob_store::BlobStore;
use super::codecs::CodecRegistry;
use super::events::DocumentEvents;
use super::repository::DocumentRepositories;
use super::templates::TemplateRegistry;
use crate::config::DocumentsConfig;

/// The document store's application service, built once at a composition
/// root and shared.
#[derive(Clone)]
pub struct DocumentService {
    repos: Arc<DocumentRepositories>,
    blobs: Arc<BlobStore>,
    codecs: Arc<CodecRegistry>,
    templates: Arc<TemplateRegistry>,
    access: Arc<DocumentAccessService>,
    events: Arc<DocumentEvents>,
    notifications: DynNotificationSink,
    brain: DynBrainSink,
    config: DocumentsConfig,
    uploads: Arc<std::sync::OnceLock<Arc<crate::uploads::UploadService>>>,
    agent_edits: Arc<AgentRateLimiter>,
    agent_rewrites: Arc<RewriteTracker>,
    tasks: BackgroundTasks,
    drive_hints: Arc<drive_hint::DriveHintGate>,
    #[cfg(feature = "collab")]
    collab: Arc<std::sync::OnceLock<std::sync::Weak<super::collab::CollabService>>>,
}

/// The collaborators a [`DocumentService`] is built from.
#[derive(Clone)]
pub struct DocumentServiceParts {
    pub repos: Arc<DocumentRepositories>,
    pub blobs: Arc<BlobStore>,
    pub codecs: Arc<CodecRegistry>,
    pub templates: Arc<TemplateRegistry>,
    pub access: Arc<DocumentAccessService>,
    pub events: Arc<DocumentEvents>,
    pub notifications: DynNotificationSink,
    pub brain: DynBrainSink,
    pub config: DocumentsConfig,
    pub tasks: BackgroundTasks,
}

impl std::fmt::Debug for DocumentService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentService")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for DocumentServiceParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentServiceParts")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl DocumentService {
    #[must_use]
    pub fn new(parts: DocumentServiceParts) -> Self {
        Self {
            repos: parts.repos,
            blobs: parts.blobs,
            codecs: parts.codecs,
            templates: parts.templates,
            access: parts.access,
            events: parts.events,
            notifications: parts.notifications,
            brain: parts.brain,
            agent_edits: Arc::new(AgentRateLimiter::new(
                parts.config.limits.agent_edits_per_hour,
                parts.config.limits.agent_edits_per_hour_per_user,
            )),
            agent_rewrites: Arc::new(RewriteTracker::new()),
            tasks: parts.tasks,
            drive_hints: Arc::default(),
            config: parts.config,
            uploads: Arc::default(),
            #[cfg(feature = "collab")]
            collab: Arc::default(),
        }
    }

    #[cfg(feature = "collab")]
    pub fn attach_collab(&self, collab: &Arc<super::collab::CollabService>) {
        if self.collab.set(Arc::downgrade(collab)).is_err() {
            tracing::warn!("A live co-editing service is already attached to the document service");
        }
    }

    #[cfg(feature = "collab")]
    pub(super) fn collab(&self) -> Option<Arc<super::collab::CollabService>> {
        self.collab.get().and_then(std::sync::Weak::upgrade)
    }

    #[must_use]
    pub fn access(&self) -> &DocumentAccessService {
        &self.access
    }

    #[must_use]
    pub const fn repositories(&self) -> &Arc<DocumentRepositories> {
        &self.repos
    }

    #[must_use]
    pub const fn blobs(&self) -> &Arc<BlobStore> {
        &self.blobs
    }

    #[must_use]
    pub const fn events(&self) -> &Arc<DocumentEvents> {
        &self.events
    }

    #[must_use]
    pub const fn config(&self) -> &DocumentsConfig {
        &self.config
    }
}
