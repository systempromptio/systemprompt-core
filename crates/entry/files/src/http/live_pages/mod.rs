//! `/api/v1/documents/live-pages/{document_id}/...`: the live-page broker
//! over HTTP.
//!
//! [`live_pages_routes`] is the route set the `files-http` member contributes
//! at `/api/v1/documents/live-pages`: every route handler-verified by the
//! document download token, with the document download gate in front of a
//! person's UI session as the gate's inner user tier (a signed-in person's web
//! session or their `ui` session, never an agent or a download token alone),
//! in the content-and-misc role group. It draws on the shared documents rate
//! scope, so a caller's live-page and document requests spend one budget, and
//! bounds every body at 4 MiB. It is mounted while `files.documents.enabled`
//! is on and the `documents` member provides the live-page surface (the
//! `live-pages` conferral row).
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

use axum::handler::Handler;
use axum::http::Method;
use axum::middleware::from_fn;
use axum::response::{IntoResponse, Response};
use systemprompt_documents::live_pages::{
    DynLivePageTools, LivePageRefusal, LivePageRepository, LivePageStore, LivePageTools,
    LivePageToolsUnavailable, LivePages,
};
use systemprompt_extension::router::role_hold::refuse_role_writes;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, NamedBodyLimit, ProvidedValue, RouteCondition, RouteLimits,
    RouteSet, RouteSpec, TokenGateDecl,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, HandlerVerifier, MissingDependency, RateLimit, Resolved,
    RouteGroup, SharedRateScope,
};

use crate::http::FilesHttpRepositories;
use crate::http::documents::{DocumentsState, download_gate};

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

impl FromState for LivePagesState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let repository: Arc<LivePageRepository> =
            Arc::clone(&r.get::<Arc<FilesHttpRepositories>>()?.live_pages);
        let store: Arc<dyn LivePageStore> = repository;
        Ok(Self::new(
            DocumentsState::from_state(r)?,
            r.get::<Arc<LivePages>>()?,
            store,
            r.optional::<DynLivePageTools>()
                .unwrap_or_else(|| Arc::new(LivePageToolsUnavailable)),
        ))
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

const LIVE: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::Documents),
        body: BodyLimit::Named(NamedBodyLimit::LivePage),
    },
);

fn held<H, T>(handler: H) -> impl Handler<T, LivePagesState>
where
    H: Handler<T, LivePagesState>,
    T: 'static,
{
    handler.layer(from_fn(refuse_role_writes))
}

#[must_use]
pub fn live_pages_routes() -> RouteSet {
    RouteSet::at::<LivePagesState>(
        BasePath::Api(ApiBase::LivePages),
        RouteGroup::ContentAndMisc,
    )
    .token_gated(
        TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::UserUi),
        |state: LivePagesState, request, next| download_gate(state.documents, request, next),
    )
    .named_limit(NamedBodyLimit::LivePage, |_state| MAX_BODY_BYTES)
    .when(RouteCondition::DocumentsEnabled)
    .when(RouteCondition::Provided(ProvidedValue::LivePages))
    .route(Method::GET, "/{id}/manifest", held(routes::manifest), LIVE)
    .route(Method::PUT, "/{id}/manifest", held(declare::declare), LIVE)
    .route(
        Method::GET,
        "/{id}/permissions",
        held(routes::permissions),
        LIVE,
    )
    .route(
        Method::POST,
        "/{id}/permissions",
        held(routes::decide),
        LIVE,
    )
    .route(
        Method::DELETE,
        "/{id}/permissions/{scope}",
        held(routes::revoke),
        LIVE,
    )
    .route(
        Method::POST,
        "/{id}/mcp/approve",
        held(calls::approve),
        LIVE,
    )
    .route(Method::POST, "/{id}/mcp/call", held(calls::call), LIVE)
    .route(
        Method::POST,
        "/{id}/artifact/publish",
        held(calls::publish),
        LIVE,
    )
    .build()
}
