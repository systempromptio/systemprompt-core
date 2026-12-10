//! [`GatewayHttpExtension`] (`gateway-http`): the gateway's handler surface.
//!
//! With the `http` feature the member contributes its route sets (the
//! gateway declarations at its own built-in prefixes, the public session
//! mint, [`crate::http::sets`], and the bridge discovery document at the web
//! root, [`crate::http::wellknown_bridge`]), provides the caller purpose its
//! API keys
//! bind ([`DynGatewayKeyPurposes`](systemprompt_extension::router::DynGatewayKeyPurposes),
//! read by the kernel's gateway role gate only from this member, the holder
//! of the gateway root prefix) and, sealed, the
//! [`GatewayHostHandles`](systemprompt_gateway::GatewayHostHandles) it builds
//! from the host seeds once the API context has sealed them (a seed that is
//! missing then refuses the context, naming the type; a child host seals no
//! context seeds, builds no handles and mounts no gateway surface) and the
//! [`GatewayHttpRepositories`](crate::http::state::GatewayHttpRepositories) it
//! builds here — the API-key check over the user repository, with the key
//! lifetime the runtime config sets, and the context materializer over the
//! context repository — and, sealed, the issuer of the `admitted-models`
//! install conferral (per-caller model admission, answered inside core),
//! provided early so an install's own early provide reads it (core members
//! resolve before install members). Once the host seeds are sealed it provides
//! the consumer catalogue (the marketplace candidate a consumer's bridge
//! manifest resolves to) conferred on `marketplace-http` under the
//! `consumer-catalog` row, and the agent catalogue (the agents the same
//! manifest offers) conferred on `agent_runs_api` under the `agent-catalog`
//! row; without the bridge views or the gateway engines both are withheld and
//! the managed consumer routes are not mounted. The
//! API mount resolves the surface's state scoped to this member, so the
//! engines, at-rest material and session mint reach it only through their
//! conferral rows.
//!
//! | profile disables | inference, token count, `/otel` | `/me/provider-credentials` | bridge Drive (`/bridge/drive/*`) |
//! |---|---|---|---|
//! | `gateway-http` | 404 (not mounted) | 404 (not mounted) | mounted (`files-http`'s admitted gateway declaration) |
//! | `ai` | mounted | 404 from the handler: `ai` confers the credential view | mounted |
//! | `documents` | mounted | mounted | the gateway build is refused: the Drive declaration's state does not resolve (the reference composition requires `documents`) |
//! | `gateway` | 404: no engines are built and nothing is mounted | 404 | 404 |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

pub const GATEWAY_HTTP_EXTENSION: &str = "gateway-http";

#[derive(Debug, Clone, Copy, Default)]
pub struct GatewayHttpExtension;

impl Extension for GatewayHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: GATEWAY_HTTP_EXTENSION,
            name: "Gateway HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    #[cfg_attr(
        not(feature = "http"),
        expect(
            unused_variables,
            reason = "the member contributes its surface only with the http feature"
        )
    )]
    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        #[cfg(feature = "http")]
        surface::contribute(c);
        Ok(())
    }
}

#[cfg(feature = "http")]
mod surface {
    use std::sync::Arc;

    use systemprompt_database::DbPool;
    use systemprompt_extension::prelude::*;
    use systemprompt_extension::profile_usage::DynProfileUsageSource;
    use systemprompt_extension::router::{DynGatewayKeyPurposes, GatewayRouteDecl};
    use systemprompt_gateway::GatewayHostHandles;
    use systemprompt_manifest::Config;
    use systemprompt_users::{ApiKeyLifetime, ApiKeyService, UserRepository};

    use crate::http::bridge::BridgeRepositories;
    use crate::http::bridge::admitted_models::AdmittedModelsIssuer;
    use crate::http::sets::{
        bridge_routes, catalogue_routes, contribute_otel, principal_bound_routes,
        public_session_routes, release_routes, traffic_routes,
    };
    use crate::http::state::{GatewayApiKeys, GatewayHttpRepositories};
    use crate::http::wellknown_bridge::bridge_discovery_routes;
    use crate::http::{agent_catalog, consumer_catalog};
    use systemprompt_oauth::repository::{BridgeHostPrefsRepository, BridgeSessionRepository};

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.provide_after_governance(key_purposes)
            .provide_sealed_after_governance(repositories)
            .provide_sealed_after_host_seeds(host_handles)
            .provide_conferred_after_host_seeds(CONSUMER_CATALOG_ROW, consumer_catalog)
            .provide_conferred_after_host_seeds(AGENT_CATALOG_ROW, agent_catalog)
            .provide_sealed(AdmittedModelsIssuer::provide)
            .routes(public_session_routes())
            .routes(bridge_discovery_routes())
            .gateway_route(GatewayRouteDecl::new(traffic_routes()).verified_by_handler())
            .gateway_route(GatewayRouteDecl::new(catalogue_routes()).verified_by_handler())
            .gateway_route(GatewayRouteDecl::new(bridge_routes()).verified_by_handler())
            .gateway_route(GatewayRouteDecl::new(release_routes()).verified_by_handler())
            .gateway_route(GatewayRouteDecl::new(principal_bound_routes()));
        contribute_otel(c);
    }

    const CONSUMER_CATALOG_ROW: ConferralName = ConferralName::new("consumer-catalog");

    const AGENT_CATALOG_ROW: ConferralName = ConferralName::new("agent-catalog");

    fn host_handles(r: &Resolved<'_>) -> Result<Arc<GatewayHostHandles>, ProvideError> {
        Ok(Arc::new(GatewayHostHandles::resolve(r)?))
    }

    fn api_keys(
        r: &Resolved<'_>,
        users: &Arc<UserRepository>,
    ) -> Result<GatewayApiKeys, ProvideError> {
        let config = r.get::<Arc<Config>>()?;
        Ok(GatewayApiKeys::new(ApiKeyService::new(
            Arc::clone(users),
            ApiKeyLifetime::from_max_days(config.api_key_max_lifetime_days),
        )))
    }

    fn key_purposes(r: &Resolved<'_>) -> Result<DynGatewayKeyPurposes, ProvideError> {
        let users = Arc::new(UserRepository::new(&r.get::<DbPool>()?));
        Ok(Arc::new(api_keys(r, &users)?))
    }

    fn repositories(r: &Resolved<'_>) -> Result<Arc<GatewayHttpRepositories>, ProvideError> {
        let db = r.get::<DbPool>()?;
        let users = Arc::new(UserRepository::new(&db));
        Ok(Arc::new(GatewayHttpRepositories {
            anonymous_access: r.get::<Arc<Config>>()?.anonymous_access,
            api_keys: api_keys(r, &users)?,
            bridge: BridgeRepositories {
                users,
                host_prefs: BridgeHostPrefsRepository::new(&db),
                sessions: BridgeSessionRepository::new(&db),
                profile_usage: r.optional::<DynProfileUsageSource>(),
            },
        }))
    }
}
