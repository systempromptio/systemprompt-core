//! `/api/v1/uploads`: resumable uploads that end in a content-addressed
//! document blob.
//!
//! `POST /` opens a session (`{name, mime, size, sha256}`) and answers its
//! part size and expiry; `PUT /{id}/parts/{n}` streams one part (any order,
//! retry freely); `GET /{id}` reports progress and the missing parts;
//! `POST /{id}/complete` verifies the hash, runs the content checks and
//! answers the `blob_ref`; `DELETE /{id}` aborts; `GET /{id}/content`
//! streams the completed blob with `Range` support. Every route also
//! accepts a signed `access_token` query instead of a session (see
//! `gate`). Handlers are thin over [`UploadService`].
//!
//! [`uploads_routes`] is the route set the `files-http` member contributes:
//! every route handler-verified by the upload token, with a person's UI
//! session as the gate's inner user tier, the `documents` rate scope on the
//! content budget under a throttle of its own, in the content-and-misc role
//! group, mounted while `files.documents.enabled` is on. The part `PUT` is
//! bounded by the configured part size plus slack. The gate marks a request it
//! verified with the token's uploader, which the mount lets past the user
//! tier. The set selects the role hold, so a remote role's write by session
//! is refused before its handler.
//!
//! [`UploadService`]: systemprompt_files::uploads::UploadService
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod content;
mod error;
mod gate;
mod handlers;
mod principal;
mod views;

use axum::http::Method;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, NamedBodyLimit, RouteCondition, RouteLimits, RouteSet, RouteSpec,
    TokenGateDecl,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RateBudget, RateLimit, RouteGroup,
};
use systemprompt_models::ApiPaths;

use self::principal::TokenUploader;
use crate::http::documents::DocumentsState;

const PART_BODY_SLACK: u64 = 64 * 1024;

const RATE: RateLimit = RateLimit::new("documents", RateBudget::Content);

const UPLOADS: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::DocumentUploadToken),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RATE,
        body: BodyLimit::Default,
    },
);

const UPLOAD_PART: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::DocumentUploadToken),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RATE,
        body: BodyLimit::Named(NamedBodyLimit::UploadPart),
    },
);

fn part_limit(state: &DocumentsState) -> usize {
    let bytes = state
        .uploads
        .limits()
        .part_size_bytes
        .saturating_add(PART_BODY_SLACK);
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

#[must_use]
pub fn uploads_routes() -> RouteSet {
    RouteSet::at::<DocumentsState>(BasePath::Api(ApiBase::Uploads), RouteGroup::ContentAndMisc)
        .token_gated_marking::<TokenUploader, _, _>(
            TokenGateDecl::user(HandlerVerifier::DocumentUploadToken, ContextKind::UserUi),
            gate::gate,
        )
        .layer(ProtectionLayer::RoleHold)
        .when(RouteCondition::DocumentsEnabled)
        .named_limit(NamedBodyLimit::UploadPart, part_limit)
        .route(Method::POST, "/", handlers::create, UPLOADS)
        .route(Method::GET, "/{id}", handlers::status, UPLOADS)
        .route(Method::DELETE, "/{id}", handlers::abort, UPLOADS)
        .route(
            Method::PUT,
            ApiPaths::uploads_relative(ApiPaths::UPLOAD_PART_ROUTE),
            handlers::put_part,
            UPLOAD_PART,
        )
        .route(
            Method::POST,
            ApiPaths::uploads_relative(ApiPaths::UPLOAD_COMPLETE_ROUTE),
            handlers::complete,
            UPLOADS,
        )
        .route(Method::GET, "/{id}/content", content::content, UPLOADS)
        .route(Method::HEAD, "/{id}/content", content::content, UPLOADS)
        .build()
}
