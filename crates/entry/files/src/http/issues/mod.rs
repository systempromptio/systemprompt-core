//! `/api/v1/issues`: bug and feedback reports over HTTP.
//!
//! A signed-in user files a report (`POST /`), lists their own (`GET /`),
//! reads one (`GET /{id}`), declares an attachment upload
//! (`POST /{id}/attachments`) and attaches it once completed
//! (`POST /{id}/attachments/{upload_id}`). The triage roles, or an admin,
//! list every report (`GET /admin`) and move one through triage
//! (`PATCH /admin/{id}`). Handlers are thin over [`IssueService`].
//!
//! [`issues_routes`] is the route set the `files-http` member contributes at
//! `/api/v1/issues`: the user gate, a user request context and the `issues`
//! rate scope on the content budget, in the content-and-misc role group.
//! Triage authorization is the routes' own check on the triage roles or admin.
//!
//! [`IssueService`]: systemprompt_files::issues::IssueService
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod admin;
mod attachments;
mod error;
mod handlers;
mod views;

use std::sync::Arc;

use axum::Router;
use axum::http::Method;
use axum::routing::{get, patch, post};
use systemprompt_documents::tokens::DocumentLinkTokens;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_files::issues::IssueService;
use systemprompt_files::uploads::UploadService;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::AuthenticatedUser;

use crate::http::error::ApiHttpError;

use crate::http::{FilesHttpSettings, handles_of};

const ISSUES: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::new("issues", RateBudget::Content),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the issue routes: the issue and upload services,
/// the authority that signs upload links and the external base URL they
/// point at.
#[derive(Clone)]
pub struct IssuesState {
    pub(crate) issues: Arc<IssueService>,
    pub(crate) uploads: Arc<UploadService>,
    pub(crate) tokens: Arc<DocumentLinkTokens>,
    pub(crate) base_url: Arc<str>,
}

impl std::fmt::Debug for IssuesState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuesState").finish_non_exhaustive()
    }
}

impl FromState for IssuesState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let handles = handles_of(r)?;
        let settings = r.get::<FilesHttpSettings>()?;
        Ok(Self {
            issues: Arc::clone(&handles.issues),
            uploads: Arc::clone(&handles.uploads),
            tokens: r.get::<Arc<DocumentLinkTokens>>()?,
            base_url: settings.api_external_url,
        })
    }
}

fn caller(req_ctx: &RequestContext) -> Result<&AuthenticatedUser, ApiHttpError> {
    req_ctx
        .user
        .as_ref()
        .ok_or_else(|| ApiHttpError::unauthorized("issue routes need an authenticated user"))
}

#[must_use]
pub fn issues_routes() -> RouteSet {
    RouteSet::at::<IssuesState>(BasePath::Api(ApiBase::Issues), RouteGroup::ContentAndMisc)
        .route(Method::GET, "/", handlers::list, ISSUES)
        .route(Method::POST, "/", handlers::file, ISSUES)
        .route(Method::GET, "/admin", admin::list, ISSUES)
        .route(Method::PATCH, "/admin/{id}", admin::set_status, ISSUES)
        .route(Method::GET, "/{id}", handlers::find, ISSUES)
        .route(
            Method::POST,
            "/{id}/attachments",
            attachments::declare,
            ISSUES,
        )
        .route(
            Method::POST,
            "/{id}/attachments/{upload_id}",
            attachments::attach,
            ISSUES,
        )
        .build()
}

pub fn router(state: IssuesState) -> Router {
    Router::new()
        .route("/", get(handlers::list).post(handlers::file))
        .route("/admin", get(admin::list))
        .route("/admin/{id}", patch(admin::set_status))
        .route("/{id}", get(handlers::find))
        .route("/{id}/attachments", post(attachments::declare))
        .route("/{id}/attachments/{upload_id}", post(attachments::attach))
        .with_state(state)
}
