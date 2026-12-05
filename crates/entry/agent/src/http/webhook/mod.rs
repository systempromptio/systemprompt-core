//! Webhook broadcast surface for context events.
//!
//! Receives A2A and AG-UI webhook payloads, loads the referenced entities, and
//! fans the resulting events out to subscribed context streams.
//! [`webhook_routes`] is the route set the `agent-http` member contributes at
//! `/api/v1/webhook`: authenticated, a user request context, the `webhook`
//! rate scope (200 per second) and the default body limit, in the agent role
//! group. Handlers read [`super::AgentHttpState`]: the conversation
//! repositories and the member's
//! [`super::ContextEventPublisher`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod broadcast_handlers;
mod context_broadcast;
pub mod error;
pub mod event_loader;
pub mod types;
pub mod validation;

use axum::Router;
use axum::http::Method;
use axum::routing::post;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteGroup};

pub use broadcast_handlers::{broadcast_a2a_event, broadcast_agui_event};
pub use context_broadcast::broadcast_context_event;
pub use types::{A2ABroadcastRequest, AgUiBroadcastRequest, WebhookRequest};

use super::AgentHttpState;

const WEBHOOK: RouteSpec = RouteSpec::new(
    AuthzPolicy::authenticated(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::new("webhook", RateBudget::PerSecond(200)),
        body: BodyLimit::Default,
    },
);

#[must_use]
pub fn webhook_routes() -> RouteSet {
    RouteSet::at::<AgentHttpState>(BasePath::Api(ApiBase::Webhook), RouteGroup::Agent)
        .route(Method::POST, "/broadcast", broadcast_context_event, WEBHOOK)
        .route(Method::POST, "/agui", broadcast_agui_event, WEBHOOK)
        .route(Method::POST, "/a2a", broadcast_a2a_event, WEBHOOK)
        .build()
}

pub fn router(state: AgentHttpState) -> Router {
    Router::new()
        .route("/broadcast", post(broadcast_context_event))
        .route("/agui", post(broadcast_agui_event))
        .route("/a2a", post(broadcast_a2a_event))
        .with_state(state)
}
