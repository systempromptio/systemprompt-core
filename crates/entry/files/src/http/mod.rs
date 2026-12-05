//! The document store's HTTP handlers.
//!
//! They are contributed as the [`issues::issues_routes`] route set at
//! `/api/v1/issues`; as the [`FilesSurface`] the API mount calls:
//! `/api/v1/documents` (with the live-page broker under
//! `/api/v1/documents/live-pages`),
//! `/api/v1/document-folders`, `/api/v1/uploads` and the anonymous
//! public-link open `/s/{token}`; and as the
//! [`DriveSurface`](systemprompt_extension::router::DriveSurface)
//! ([`drive::FilesDriveSurface`]) the bridge Drive feed the API mounts under
//! the gateway.
//!
//! [`FilesHttpSurface::build`] reads the `files-http` route-scoped state: the
//! open document store cell, the member's open [`FilesHttpSettings`], the
//! [`DocumentLinkTokens`](systemprompt_documents::tokens::DocumentLinkTokens)
//! view conferred on `files-http` and the member's own
//! [`FilesHttpRepositories`]. The layering (gates, rate limits, policies)
//! stays the API's. The member also provides, sealed, the
//! [`host::FilesHttpHost`]: the user provider and client-address resolver a
//! route state built as a route set reads.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod documents;
pub mod drive;
mod error;
pub mod host;
pub mod issues;
pub mod live_pages;
pub mod uploads;
mod user_content;

use std::sync::Arc;

use systemprompt_documents::live_pages::{
    DynLivePageTools, LivePageRepository, LivePageStore, LivePageToolsUnavailable, LivePages,
};
use systemprompt_extension::router::{
    DocumentRoutes, FilesRouteState, FilesRoutes, FilesSurface, FilesSurfaceError, TokenGatedRoutes,
};
use systemprompt_extension::{MissingDependency, Resolved};
use systemprompt_files::documents::{DocumentsHandles, DocumentsHandlesSlot, bound};
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::UiSessionConfig;
use systemprompt_users::UserRepository;

use self::documents::DocumentsState;
use self::live_pages::LivePagesState;

/// The repositories the files routes read, built once in the member's
/// provide.
#[derive(Debug)]
pub struct FilesHttpRepositories {
    pub users: Arc<UserRepository>,
    pub live_pages: Arc<LivePageRepository>,
}

/// The configuration facts the files routes read, copied out of the
/// application configuration by the member's provide.
#[derive(Debug, Clone)]
pub struct FilesHttpSettings {
    pub ui_session: UiSessionConfig,
    pub api_external_url: Arc<str>,
}

impl FilesHttpSettings {
    #[must_use]
    pub fn of(config: &Config) -> Self {
        Self {
            ui_session: config.ui_session,
            api_external_url: Arc::from(config.api_external_url.as_str()),
        }
    }
}

/// The `files-http` member's [`FilesSurface`].
#[derive(Debug, Clone, Copy, Default)]
pub struct FilesHttpSurface;

impl FilesSurface for FilesHttpSurface {
    fn build(&self, state: FilesRouteState<'_>) -> Result<FilesRoutes, FilesSurfaceError> {
        let documents = match DocumentsState::build(&state)? {
            Some(documents) => {
                let live = live_pages_state(&state, &documents)?;
                Some(document_routes(documents, live))
            },
            None => None,
        };
        Ok(FilesRoutes { documents })
    }
}

// Why: without the `documents` member there is no live-page surface, and the
// live-page routes are not mounted (404).
fn live_pages_state(
    state: &FilesRouteState<'_>,
    documents: &DocumentsState,
) -> Result<Option<LivePagesState>, FilesSurfaceError> {
    let Some(live) = state.resolved.optional::<Arc<LivePages>>() else {
        return Ok(None);
    };
    let repositories = state.resolved.get::<Arc<FilesHttpRepositories>>()?;
    let repository: Arc<LivePageRepository> = Arc::clone(&repositories.live_pages);
    let store: Arc<dyn LivePageStore> = repository;
    Ok(Some(LivePagesState::new(
        documents.clone(),
        live,
        store,
        state
            .resolved
            .optional::<DynLivePageTools>()
            .unwrap_or_else(|| Arc::new(LivePageToolsUnavailable)),
    )))
}

fn document_routes(state: DocumentsState, live: Option<LivePagesState>) -> DocumentRoutes {
    let download_gate = state.clone();
    let upload_gate = state.clone();
    let mut user_routes = documents::router(state.clone());
    if let Some(live) = live {
        user_routes = user_routes.nest(live_pages::LIVE_PAGES_PREFIX, live_pages::router(live));
    }
    DocumentRoutes {
        documents: TokenGatedRoutes {
            user_routes,
            token_gate: Box::new(move |routes| {
                documents::with_download_tokens(routes, download_gate)
            }),
        },
        uploads: TokenGatedRoutes {
            user_routes: uploads::router(state.clone()),
            token_gate: Box::new(move |routes| uploads::with_upload_tokens(routes, upload_gate)),
        },
        public_link: documents::public_link::router(
            Arc::clone(&state.service),
            Arc::clone(&state.client_ip),
        ),
        folders: documents::folders_router(state),
    }
}

pub(crate) fn handles_of(r: &Resolved<'_>) -> Result<Arc<DocumentsHandles>, MissingDependency> {
    let slot = r.get::<DocumentsHandlesSlot>()?;
    bound(&slot)
        .map(Arc::clone)
        .map_err(|_unbound| MissingDependency::of::<DocumentsHandlesSlot>())
}

pub(crate) fn files_handles(
    state: &FilesRouteState<'_>,
) -> Result<Arc<DocumentsHandles>, FilesSurfaceError> {
    let slot = state.resolved.get::<DocumentsHandlesSlot>()?;
    Ok(Arc::clone(
        bound(&slot).map_err(|_unbound| FilesSurfaceError::Unbound)?,
    ))
}
