//! `/api/v1/documents/live-pages/{document_id}/...`: the live-page broker
//! over HTTP.
//!
//! The API mounts the router at `/api/v1/documents/live-pages` behind the
//! document download gate and the user gate: a signed-in person's web session
//! or their `ui` session, never an agent or a download token alone. It draws
//! on the shared documents rate scope, so a caller's live-page and document
//! requests spend one budget.
//!
//! Every route takes the person: the authenticated session the request
//! carries, resolved to the account's current roles, never an agent token's
//! own standing. A remote role's write to any of them is refused before its
//! handler (`refuse_role_writes`), and the API's role gate refuses a role
//! every route here. The document is read through [`DocumentService`] as that
//! person, so a page they cannot see is a 404 exactly as in Drive, and every
//! decision past that is the app layer's
//! (`systemprompt_documents::live_pages`). The manifest (read, and `PUT` to
//! declare it), permissions, approve, call and publish routes are here; the
//! framed page and its runtime script are not served yet. The tool seam is
//! the composition's `DynLivePageTools` when one is provided (the facade's
//! `live_page_tools` member, over core's MCP client with the viewer's own
//! session), and the refusing seam otherwise.
//!
//! [`DocumentService`]: systemprompt_files::documents::DocumentService
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod calls;
mod declare;
mod page;
mod routes;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use systemprompt_documents::live_pages::{
    LivePageRefusal, LivePageStore, LivePageTools, LivePages,
};

use systemprompt_extension::router::role_hold::refuse_role_writes;

use crate::http::documents::DocumentsState;

const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

/// Router-scoped state of the live-page routes.
#[derive(Clone)]
pub struct LivePagesState {
    pub(crate) documents: DocumentsState,
    pub(crate) live: Arc<LivePages>,
    pub(crate) store: Arc<dyn LivePageStore>,
    pub(crate) tools: Arc<dyn LivePageTools>,
}

impl std::fmt::Debug for LivePagesState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LivePagesState").finish_non_exhaustive()
    }
}

impl LivePagesState {
    #[must_use]
    pub fn new(
        documents: DocumentsState,
        live: Arc<LivePages>,
        store: Arc<dyn LivePageStore>,
        tools: Arc<dyn LivePageTools>,
    ) -> Self {
        Self {
            documents,
            live,
            store,
            tools,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Refused(pub(crate) LivePageRefusal);

impl From<LivePageRefusal> for Refused {
    fn from(refusal: LivePageRefusal) -> Self {
        Self(refusal)
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        let status = axum::http::StatusCode::from_u16(self.0.code.http_status())
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        if status.is_server_error() {
            tracing::warn!(error_key = self.0.code.as_str(), message = %self.0.message, "a live-page request failed");
        }
        (status, axum::Json(self.0.body())).into_response()
    }
}

pub fn router(state: LivePagesState) -> Router {
    Router::new()
        .route(
            "/{id}/manifest",
            get(routes::manifest).put(declare::declare),
        )
        .route(
            "/{id}/permissions",
            get(routes::permissions).post(routes::decide),
        )
        .route("/{id}/permissions/{scope}", delete(routes::revoke))
        .route("/{id}/mcp/approve", post(calls::approve))
        .route("/{id}/mcp/call", post(calls::call))
        .route("/{id}/artifact/publish", post(calls::publish))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .route_layer(axum::middleware::from_fn(refuse_role_writes))
        .with_state(state)
}
