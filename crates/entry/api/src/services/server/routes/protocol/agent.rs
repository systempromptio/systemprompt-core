//! The agent protocol mount: the A2A proxy.
//!
//! The A2A proxy is mounted at `/api/v1/agents` behind the authenticated
//! gate with the A2A context, the agent body limit and the `agents` scope.
//! The exact `/api/v1/agents/registry` reservation belongs to a core member:
//! with no admitted route set at that base, an authenticated caller gets 404
//! there from the kernel's own declaration under the user context, so the
//! request never reaches the proxy's `/{service_name}` route or its A2A
//! context extraction. The webhook broadcasts, the event streams and the
//! well-known agent cards are the `agent-http` member's own route sets,
//! mounted with the admitted composition.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use axum::http::StatusCode;
use axum::routing::any;
use systemprompt_extension::router::{ApiBase, BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteGroup};
use systemprompt_models::modules::ApiPaths;

use super::{MountCtx, declare};
use crate::services::middleware::MountError;

const REGISTRY_BASE: BaseRef = BaseRef::Path(BasePath::Api(ApiBase::AgentsRegistry));

pub(in crate::services::server::routes) fn mount_agent(
    mut router: Router,
    mount: &MountCtx<'_>,
) -> Result<Router, MountError> {
    let group = RouteGroup::Agent;

    if registry_unserved(mount) {
        router = mount.mount(
            router,
            declare(
                Router::new().route("/", any(|| async { StatusCode::NOT_FOUND })),
                ApiPaths::AGENTS_REGISTRY,
                AuthzPolicy::authenticated(),
                ContextKind::User,
                group,
            ),
        )?;
    }

    mount.mount(
        router,
        declare(
            crate::routes::proxy::agents::router(mount.ctx),
            ApiPaths::AGENTS_BASE,
            AuthzPolicy::authenticated(),
            ContextKind::A2a,
            group,
        )
        .with_body_limit(systemprompt_models::net::AGENT_REQUEST_BODY_LIMIT_BYTES)
        .with_rate_limit(RateLimit::new("agents", RateBudget::Agents)),
    )
}

fn registry_unserved(mount: &MountCtx<'_>) -> bool {
    !mount
        .composed
        .admitted
        .routes()
        .iter()
        .any(|set| set.set.base() == REGISTRY_BASE)
}
