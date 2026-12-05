//! `/api/v1/documents` and `/api/v1/document-folders`: the shared document
//! store over HTTP.
//!
//! Every handler is thin: it resolves the caller, converts path and query
//! values to typed ids, calls [`DocumentService`] and maps the outcome. The
//! service authorizes every call; a handler never reads the store or the
//! blob store directly. Content is streamed with the quoted revision id as
//! the `ETag` and the content hash in `x-document-content-sha256`, and writes
//! name that revision in `If-Match`. With the
//! `collab` feature the `/{id}/collab/*` routes co-edit HTML and Markdown
//! documents live. `/{id}/live` is the document's live channel and
//! `/{id}/collab/awareness` posts awareness; both work without an engine.
//! Sharing, transfer, delete and agent-cap writes sit behind the RFC 9470
//! step-up a person's UI session must meet
//! ([`require_recent_sign_in`](systemprompt_extension::router::require_recent_sign_in)).
//!
//! [`documents_routes`] is the route set the `files-http` member contributes
//! at `/api/v1/documents`, and [`folders_routes`] the one at
//! `/api/v1/document-folders`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
pub mod actor_scope;
mod agent_cap;
mod caller;
#[cfg(feature = "collab")]
mod collab;
#[cfg(feature = "collab")]
pub mod collab_updates;
mod comments;
mod commits;
mod content;
mod download;
mod export;
mod external;
mod folder_inherit;
mod folder_sharing;
mod folders;
mod history;
mod import;
mod invites;
mod items;
mod items_multipart;
mod lifecycle;
mod listing;
mod live;
mod media;
mod people;
mod proposals;
pub mod public_link;
mod read;
mod rendered;
mod requests;
mod role_hold;
mod routes;
mod schema;
mod sharing;
mod thumbnail;
mod views;

use std::sync::Arc;

use systemprompt_documents::http::body_limit;
use systemprompt_documents::thumbnails::{THUMBNAIL_CACHE_BUDGET, ThumbnailCache};
use systemprompt_documents::tokens::DocumentLinkTokens;
use systemprompt_extension::router::{FilesRouteState, FilesSurfaceError};
use systemprompt_extension::{FromState, MissingDependency, Resolved};
#[cfg(feature = "collab")]
use systemprompt_files::documents::collab::CollabService;
use systemprompt_files::documents::{DocumentService, DocumentsHandles};
use systemprompt_files::uploads::UploadService;
#[cfg(feature = "collab")]
use systemprompt_traits::BackgroundTasks;
use systemprompt_traits::{DriveHeldWrites, DynContextDirectory, UserProvider};
use systemprompt_users::UserRepository;

use crate::http::host::FilesHttpHost;
use crate::http::{FilesHttpRepositories, files_handles, handles_of};

pub use folders::folders_routes;
pub use routes::documents_routes;

/// Router-scoped state of the document and upload routes.
///
/// The one document service, the upload service, the user provider that
/// resolves a caller's roles and the held-call ledger a remote role's write is
/// held against.
#[derive(Clone)]
pub struct DocumentsState {
    pub(crate) service: Arc<DocumentService>,
    pub(crate) uploads: Arc<UploadService>,
    pub(crate) users: Arc<dyn UserProvider>,
    pub(crate) user_repository: Arc<UserRepository>,
    pub(crate) tokens: Arc<DocumentLinkTokens>,
    pub(crate) contexts: DynContextDirectory,
    pub(crate) thumbnails: Arc<ThumbnailCache>,
    pub(crate) held: Option<DriveHeldWrites>,
    #[cfg(feature = "collab")]
    pub(crate) collab: Arc<CollabService>,
    #[cfg(feature = "collab")]
    pub(crate) background: BackgroundTasks,
}

impl std::fmt::Debug for DocumentsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentsState").finish_non_exhaustive()
    }
}

impl FromState for DocumentsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let handles = handles_of(r)?;
        let service = handles
            .service
            .clone()
            .ok_or_else(MissingDependency::of::<Arc<DocumentService>>)?;
        Self::assemble(r, &handles, service)
    }
}

impl DocumentsState {
    pub fn build(state: &FilesRouteState<'_>) -> Result<Option<Self>, FilesSurfaceError> {
        let handles = files_handles(state)?;
        let Some(service) = handles.service.clone() else {
            return Ok(None);
        };
        Ok(Some(Self::assemble(&state.resolved, &handles, service)?))
    }

    fn assemble(
        r: &Resolved<'_>,
        handles: &DocumentsHandles,
        service: Arc<DocumentService>,
    ) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<FilesHttpHost>>()?;
        Ok(Self {
            service,
            uploads: Arc::clone(&handles.uploads),
            users: Arc::clone(&host.users),
            user_repository: Arc::clone(&r.get::<Arc<FilesHttpRepositories>>()?.users),
            tokens: r.get::<Arc<DocumentLinkTokens>>()?,
            contexts: Arc::clone(&handles.contexts),
            thumbnails: Arc::new(ThumbnailCache::new(THUMBNAIL_CACHE_BUDGET)),
            held: r.optional::<DriveHeldWrites>(),
            #[cfg(feature = "collab")]
            collab: Arc::clone(&handles.collab),
            #[cfg(feature = "collab")]
            background: r.tasks().clone(),
        })
    }

    #[must_use]
    pub fn service(&self) -> &DocumentService {
        &self.service
    }

    #[must_use]
    pub fn max_body_bytes(&self) -> usize {
        body_limit(&self.service)
    }
}

pub(crate) fn with_download_tokens(router: axum::Router, state: DocumentsState) -> axum::Router {
    router.layer(axum::middleware::from_fn_with_state(state, download::gate))
}
