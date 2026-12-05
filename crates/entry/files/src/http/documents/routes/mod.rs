//! [`documents_routes`]: the route set the `files-http` member contributes at
//! `/api/v1/documents`.
//!
//! Every route is handler-verified by the download token, with a person's UI
//! session as the gate's inner user tier, the shared `documents` rate scope
//! (the live-page broker beside it draws on the same throttle) and the
//! configured document body limit, in the content-and-misc role group, mounted
//! while `files.documents.enabled` is on. The download gate answers a signed
//! content link before the user tier ([`download::gate`]). The set selects
//! the session cookie's same-origin scope and the role hold, and the RFC 9470
//! recent sign-in step-up on the delete, agent-cap, transfer, revoke-all,
//! access-grant, grant, revoke, public-link and invite writes. Each handler
//! runs as the request's actor ([`actor_scope::act`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::State;
use axum::handler::Handler;
use axum::http::Method;
use axum::middleware::from_fn;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, NamedBodyLimit, RouteCondition, RouteLimits, RouteSet,
    RouteSetBuilder, RouteSpec, StepUp, StepUpWindow, TokenGateDecl,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RateLimit, RouteGroup,
    SharedRateScope,
};

use super::{DocumentsState, actor_scope, download, external, invites};
#[cfg(feature = "collab")]
use super::{collab, collab_updates};

mod access;
mod items;
mod review;

pub(super) const DOCUMENTS: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::Documents),
        body: BodyLimit::Named(NamedBodyLimit::DocumentContent),
    },
);

pub(super) const RECENT_SIGN_IN: StepUp = StepUp::RecentSignIn(StepUpWindow::UiSession);

pub(super) type Documents = RouteSetBuilder<DocumentsState>;

pub(super) fn acting<H, T>(handler: H) -> impl Handler<T, DocumentsState>
where
    H: Handler<T, DocumentsState>,
    T: 'static,
{
    handler.layer(from_fn(actor_scope::act))
}

#[must_use]
pub fn documents_routes() -> RouteSet {
    let documents = RouteSet::at::<DocumentsState>(
        BasePath::Api(ApiBase::Documents),
        RouteGroup::ContentAndMisc,
    )
    .token_gated(
        TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::UserUi),
        |state, request, next| download::gate(State(state), request, next),
    )
    .layer(ProtectionLayer::SameOriginActorScope)
    .layer(ProtectionLayer::RoleHold)
    .when(RouteCondition::DocumentsEnabled)
    .named_limit(
        NamedBodyLimit::DocumentContent,
        DocumentsState::max_body_bytes,
    );
    let documents = external_routes(with_collab(documents));
    let documents = review::proposal_routes(review::comment_routes(review::view_routes(documents)));
    let documents = items::item_content_routes(items::item_routes(documents));
    let documents = items::item_export_routes(documents);
    access::grant_routes(access::access_routes(documents)).build()
}

#[cfg(feature = "collab")]
fn with_collab(documents: Documents) -> Documents {
    documents
        .route(
            Method::POST,
            "/{id}/collab/join",
            acting(collab::join),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/collab/updates",
            acting(collab_updates::updates),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/collab/leave",
            acting(collab::leave),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/collab/cursor",
            acting(collab::cursor),
            DOCUMENTS,
        )
}

#[cfg(not(feature = "collab"))]
const fn with_collab(documents: Documents) -> Documents {
    documents
}

fn external_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/public-links",
            acting(external::list_public_links),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/public-links",
            acting(external::create_public_link),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::DELETE,
            "/{id}/public-links/{link_id}",
            acting(external::revoke_public_link),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::GET,
            "/{id}/invites",
            acting(invites::list_invites),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/invites",
            acting(invites::create_invite),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::DELETE,
            "/{id}/invites/{invite_id}",
            acting(invites::revoke_invite),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::POST,
            "/invites/claim",
            acting(invites::claim_invite),
            DOCUMENTS,
        )
}
