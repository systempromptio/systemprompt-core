//! The two knowledge route sets, each with a user request context in the
//! content-and-misc role group under the `knowledge` rate-limit scope: the
//! user routes at [`KNOWLEDGE_BASE`] behind the user gate, and the admin
//! console routes at
//! [`ADMIN_KNOWLEDGE_BASE`](crate::paths::ADMIN_KNOWLEDGE_BASE), the kernel
//! admin subtree reserved for `knowledge-http`, behind the admin gate. An
//! upload carries its own body limit, [`MAX_ASSET_BYTES`]; every other route
//! the default one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::Method;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSetBuilder, RouteSpec,
};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteGroup};

use super::{KnowledgeHttpState, access, admin, assets, read, write};
use crate::paths::{
    ANSWER, ASSET, ASSET_STREAM, CONSOLE, DOCUMENT, DOCUMENT_ACCESS, DOCUMENT_ASSETS,
    DOCUMENT_INHERIT, DOCUMENT_MOVE, DOCUMENT_RESTORE, DOCUMENT_REVISIONS, DOCUMENT_TRASH,
    DOCUMENT_VARIANT, DOCUMENT_VARIANTS, DOCUMENTS, KNOWLEDGE_BASE, MAX_ASSET_BYTES, PEOPLE,
    REINDEX, SEARCH, SPACE, SPACE_ACCESS, SPACES, TREE,
};

pub const KNOWLEDGE_BASE_PATH: BasePath = BasePath::Api(ApiBase::Extension(KNOWLEDGE_BASE));
pub const ADMIN_KNOWLEDGE_PATH: BasePath = BasePath::Api(ApiBase::AdminKnowledge);
const RATE: RateLimit = RateLimit::new("knowledge", RateBudget::Content);
const LIMITS: RouteLimits = RouteLimits {
    rate: RATE,
    body: BodyLimit::Default,
};
const USER: RouteSpec = RouteSpec::new(AuthzPolicy::user(), ContextKind::User, LIMITS);
const UPLOAD: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RATE,
        body: BodyLimit::Bytes(MAX_ASSET_BYTES),
    },
);
const ADMIN: RouteSpec = RouteSpec::new(AuthzPolicy::admin(), ContextKind::User, LIMITS);

fn set() -> RouteSetBuilder<KnowledgeHttpState> {
    RouteSet::at::<KnowledgeHttpState>(KNOWLEDGE_BASE_PATH, RouteGroup::ContentAndMisc)
}

#[must_use]
pub fn user_routes() -> RouteSet {
    set()
        .route(Method::GET, TREE, read::tree, USER)
        .route(Method::POST, SPACES, write::create_space, USER)
        .route(Method::PUT, SPACE, write::edit_space, USER)
        .route(Method::GET, SPACE_ACCESS, access::space_access, USER)
        .route(Method::PUT, SPACE_ACCESS, access::set_space_access, USER)
        .route(Method::POST, DOCUMENTS, write::create_document, USER)
        .route(Method::GET, DOCUMENT, read::document, USER)
        .route(Method::GET, DOCUMENT_VARIANTS, read::variants, USER)
        .route(Method::PUT, DOCUMENT_VARIANT, write::save_variant, USER)
        .route(Method::GET, DOCUMENT_REVISIONS, read::revisions, USER)
        .route(Method::POST, DOCUMENT_MOVE, write::move_document, USER)
        .route(Method::POST, DOCUMENT_TRASH, write::trash, USER)
        .route(Method::POST, DOCUMENT_RESTORE, write::restore, USER)
        .route(Method::GET, DOCUMENT_ACCESS, access::document_access, USER)
        .route(
            Method::PUT,
            DOCUMENT_ACCESS,
            access::set_document_access,
            USER,
        )
        .route(Method::PUT, DOCUMENT_INHERIT, access::set_inherit, USER)
        .route(Method::GET, DOCUMENT_ASSETS, assets::list, USER)
        .route(Method::POST, DOCUMENT_ASSETS, assets::upload, UPLOAD)
        .route(Method::GET, ASSET, assets::serve, USER)
        .route(Method::GET, ASSET_STREAM, assets::stream, USER)
        .route(Method::GET, PEOPLE, read::people, USER)
        .route(Method::POST, SEARCH, read::search, USER)
        .route(Method::POST, ANSWER, read::answer, USER)
        .build()
}

#[must_use]
pub fn admin_routes() -> RouteSet {
    RouteSet::at::<KnowledgeHttpState>(ADMIN_KNOWLEDGE_PATH, RouteGroup::ContentAndMisc)
        .route(Method::GET, CONSOLE, admin::console, ADMIN)
        .route(Method::POST, REINDEX, admin::reindex, ADMIN)
        .build()
}
