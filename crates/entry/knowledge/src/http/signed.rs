//! The signed download route: one file a signed link names, with no token.
//!
//! `GET /api/v1/knowledge/assets/{asset_id}/signed?expires=&sig=` is public:
//! the link's HMAC over the file and its expiry under the instance's link key
//! ([`crate::mcp::links`]) is its permission, checked in constant time before
//! anything is read. A link that expired or does not match is 403; an
//! instance with no link key serves no signed link (404). The file is
//! streamed under the same guard headers as every served file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::Method;
use axum::response::Response;
use serde::Deserialize;
use systemprompt_extension::prelude::Contributions;
use systemprompt_extension::router::{BodyLimit, RouteLimits, RouteSet, RouteSpec};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_identifiers::KnowledgeAssetId;

use super::assets::streamed;
use super::{KNOWLEDGE_BASE_PATH, KnowledgeHttpError};
use crate::backend::{DynKnowledgeBackend, KnowledgeFailure};
use crate::mcp::links::{KnowledgeLinks, LinkCheck, LinkPurpose};
use crate::paths::SIGNED_ASSET;

const PUBLIC: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("knowledge", RateBudget::Content),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the signed route: the backend and the link key.
#[derive(Debug, Clone)]
pub struct KnowledgeSignedState {
    backend: DynKnowledgeBackend,
    links: Option<KnowledgeLinks>,
}

impl KnowledgeSignedState {
    #[must_use]
    pub const fn new(backend: DynKnowledgeBackend, links: Option<KnowledgeLinks>) -> Self {
        Self { backend, links }
    }
}

impl FromState for KnowledgeSignedState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            backend: r.get()?,
            links: r.optional::<KnowledgeLinks>(),
        })
    }
}

/// The expiry and the signature a signed link carries.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SignedParams {
    pub expires: i64,
    pub sig: String,
}

pub async fn signed(
    State(state): State<KnowledgeSignedState>,
    Path(asset): Path<KnowledgeAssetId>,
    Query(params): Query<SignedParams>,
) -> Result<Response, KnowledgeHttpError> {
    let links = state.links.as_ref().ok_or(KnowledgeFailure::NotFound)?;
    let check = LinkCheck {
        purpose: LinkPurpose::Download,
        subject: asset.as_str(),
        expires: params.expires,
        signature: &params.sig,
    };
    links
        .verify(&check, chrono::Utc::now())
        .map_err(|_refused| KnowledgeFailure::Forbidden)?;
    let file = state.backend.open_linked_asset(&asset).await?;
    Ok(streamed(file))
}

pub fn contribute(c: &mut Contributions<'_>) {
    c.routes(signed_routes());
}

#[must_use]
pub fn signed_routes() -> RouteSet {
    RouteSet::at::<KnowledgeSignedState>(KNOWLEDGE_BASE_PATH, RouteGroup::ContentAndMisc)
        .route(Method::GET, SIGNED_ASSET, signed, PUBLIC)
        .build()
}
