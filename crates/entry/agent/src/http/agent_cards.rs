//! `/.well-known` agent-card endpoints: default card, by-name lookup, listing.
//!
//! [`agent_card_routes`] is the route set the `agent-http` member contributes
//! at the web root: the public gate, a public request context, no rate limit
//! and the default body limit, in the well-known role group. Its three paths
//! are the member's reserved rows nested in the kernel's `/.well-known`
//! namespace, and its conferral pins the set to them. Handlers read
//! [`AgentCardsState`]: the services view and the open [`AgentCardSite`] the
//! agent member provides. Every card served here is the public view
//! (`AgentCard::public_view`), and only enabled agents (not dev-only ones on
//! a cloud install) are listed or found by name.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::Method;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use systemprompt_agent::services::registry::{AgentCardSite, AgentRegistry};
use systemprompt_extension::router::{
    ApiHttpError, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateLimit, Resolved, RouteGroup,
};
use systemprompt_identifiers::AgentName;
use systemprompt_manifest::services::ServicesView;
use systemprompt_models::api::ApiError;
use systemprompt_models::modules::ApiPaths;

/// Router-scoped state of the agent-card routes.
#[derive(Clone, Debug)]
pub struct AgentCardsState {
    pub services: ServicesView,
    pub site: Arc<AgentCardSite>,
}

impl FromState for AgentCardsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            services: r.get::<ServicesView>()?,
            site: r.get::<Arc<AgentCardSite>>()?,
        })
    }
}

const AGENT_CARD: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    },
);

#[must_use]
pub fn agent_card_routes() -> RouteSet {
    RouteSet::at::<AgentCardsState>(BasePath::Web(WebBase::Root), RouteGroup::WellKnown)
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_AGENT_CARD,
            handle_default_agent_card,
            AGENT_CARD,
        )
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_AGENT_CARDS,
            handle_list_agent_cards,
            AGENT_CARD,
        )
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_AGENT_CARD_ROUTE,
            handle_agent_card_by_name,
            AGENT_CARD,
        )
        .build()
}

pub fn router(state: AgentCardsState) -> Router {
    Router::new()
        .route(
            ApiPaths::WELLKNOWN_AGENT_CARD,
            get(handle_default_agent_card),
        )
        .route(
            ApiPaths::WELLKNOWN_AGENT_CARDS,
            get(handle_list_agent_cards),
        )
        .route(
            ApiPaths::WELLKNOWN_AGENT_CARD_ROUTE,
            get(handle_agent_card_by_name),
        )
        .with_state(state)
}

async fn handle_default_agent_card(
    State(state): State<AgentCardsState>,
) -> Result<impl IntoResponse, ApiHttpError> {
    let registry = AgentRegistry::new(&state.services);

    let default_agent = registry.get_default_agent(state.site.cloud).map_err(|e| {
        tracing::error!(error = %e, "Failed to get default agent");
        ApiError::not_found("Default agent not found")
    })?;

    let mut agent_card = registry
        .to_agent_card(&default_agent.name, state.site.card_site(), vec![], None)
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to create agent card");
            ApiError::internal("Failed to create agent card", e)
        })?;
    agent_card.public_view();

    Ok(Json(json!(agent_card)))
}

async fn handle_agent_card_by_name(
    State(state): State<AgentCardsState>,
    Path(agent_name): Path<String>,
) -> Result<impl IntoResponse, ApiHttpError> {
    let agent_name =
        AgentName::try_new(agent_name.trim_end_matches(".json")).map_err(ApiError::from)?;
    let registry = AgentRegistry::new(&state.services);

    let listed = registry
        .list_enabled_agents(state.site.cloud)
        .into_iter()
        .any(|agent| agent.name == agent_name.as_str());
    if !listed {
        tracing::warn!(agent = %agent_name, "Agent not found among enabled agents");
        return Err(ApiError::not_found(format!("Agent '{}' not found", agent_name)).into());
    }

    let mut agent_card = registry
        .to_agent_card(agent_name.as_str(), state.site.card_site(), vec![], None)
        .map_err(|e| {
            tracing::error!(agent = %agent_name, error = %e, "Failed to create agent card");
            ApiError::internal("Failed to create agent card", e)
        })?;
    agent_card.public_view();

    Ok(Json(json!(agent_card)))
}

async fn handle_list_agent_cards(
    State(state): State<AgentCardsState>,
) -> Result<impl IntoResponse, ApiHttpError> {
    let registry = AgentRegistry::new(&state.services);
    let site = state.site.card_site();

    let cards: Vec<_> = registry
        .list_enabled_agents(state.site.cloud)
        .into_iter()
        .filter_map(|agent| registry.to_agent_card(&agent.name, site, vec![], None).ok())
        .map(|mut card| {
            card.public_view();
            card
        })
        .collect();

    Ok(Json(json!(cards)))
}
