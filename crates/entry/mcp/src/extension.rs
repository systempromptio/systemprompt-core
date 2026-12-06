//! [`McpHttpExtension`] (`mcp-http`): the MCP registry route set and the
//! `plugins mcp` commands.
//!
//! With `http` it contributes three route sets in the MCP-and-stream role
//! group and one in the discovery group: `GET /api/v1/mcp/registry`, behind the
//! public gate with a public request context under the `mcp_registry`
//! rate-limit scope and budget, whose conferral pins the set to that one route;
//! and the tool-execution lookup `GET /api/v1/mcp/executions/{id}`,
//! authenticated with a user context under the `mcp` rate scope and budget; the
//! MCP proxy at `/api/v1/mcp/{server}/…`, deferred to its handler with the MCP
//! context under the shared `mcp` proxy scope and mounted only while the
//! backends are provided; and the public, unthrottled `GET /api/v1/mcp`
//! discovery document. Each set's shape equals the
//! reference composition's conferral for `mcp-http` at its base. The
//! registry handler reads the MCP server registry the `mcp` member provides.
//!
//! With `cli` it contributes the `plugins mcp` group under the kernel's
//! `plugins` group, requesting the `services-tree` grant (for the API's
//! external URL) and the `caller-session` grant its reserved path lists. The
//! commands read the registry and the read-only `Arc<McpServiceObserver>` the
//! `mcp` member provides; none of them can start, stop or signal a server,
//! and `tools` and `call` reach a server only through the API's MCP proxy
//! with the caller's own session. The member `requires` each value it reads.
//!
//! With `http` it provides, open, the
//! [`McpHttpSettings`](crate::http::proxy_routes::McpHttpSettings) the
//! discovery document reads (the external URL, copied from the
//! configuration), and, sealed, the
//! [`McpHttpRepositories`](crate::http::McpHttpRepositories) the lookup reads
//! (the tool-execution ledger, built here), and, sealed and after governance,
//! the
//! [`DynProxyBackendResolver`](systemprompt_extension::router::DynProxyBackendResolver)
//! the kernel's MCP proxy engine forwards through
//! ([`McpProxyBackends`](crate::http::proxy::McpProxyBackends): it mints
//! per-user provider bearers with the connector-token cache and the secret
//! lookup, so only the kernel reads it). With `mcp-http` disabled the lookup
//! and the MCP proxy are not mounted (404).
//!
//! The proxy routes hand each request to the kernel's engine through the
//! conferred `McpProxyEngine`; the engine, which also answers a service's MCP
//! OAuth metadata documents, the MCP child host and `admin mcp` are the
//! kernel's.
//!
//! | profile disables | registry route | `plugins mcp` |
//! |---|---|---|
//! | `mcp-http` | 404 (executions lookup, proxy and discovery too) | refused at dispatch |
//! | `mcp` | boot refused (unmet requirements) | boot refused |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

pub const MCP_HTTP_EXTENSION: &str = "mcp-http";

/// The member that contributes the MCP registry route set and commands.
#[derive(Debug, Clone, Copy, Default)]
pub struct McpHttpExtension;

impl Extension for McpHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: MCP_HTTP_EXTENSION,
            name: "MCP HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    #[cfg_attr(
        not(any(feature = "http", feature = "cli")),
        expect(
            unused_variables,
            reason = "the member contributes only with the http or cli feature"
        )
    )]
    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        #[cfg(any(feature = "http", feature = "cli"))]
        c.requires::<std::sync::Arc<dyn systemprompt_traits::McpRegistryProvider>>();
        #[cfg(feature = "http")]
        surface::contribute(c);
        #[cfg(feature = "cli")]
        commands::contribute(c);
        Ok(())
    }
}

#[cfg(feature = "http")]
mod surface {
    use std::sync::Arc;

    use systemprompt_database::DbPool;
    use systemprompt_extension::prelude::*;
    use systemprompt_extension::router::DynProxyBackendResolver;
    use systemprompt_manifest::Config;
    use systemprompt_manifest::services::{ServicesView, SystemAdmin};
    use systemprompt_mcp::repository::{McpProxySessionRepository, ToolUsageRepository};
    use systemprompt_mcp::services::DeploymentService;
    use systemprompt_mcp::services::client::{McpClient, McpClientLimits};
    use systemprompt_mcp::{ArtifactIngest, IntentClaimService, RegistryService};
    use systemprompt_security::credential::TokenCache;
    use systemprompt_traits::{DynToolCallIntentClaims, SecretLookup};

    use crate::http::proxy::{AuditSinks, McpProxyBackends};
    use crate::http::proxy_routes::{McpHttpSettings, discovery_routes, proxy_routes};
    use crate::http::{McpHttpRepositories, executions_routes, registry_routes};

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.routes(registry_routes())
            .routes(executions_routes())
            .routes(proxy_routes())
            .routes(discovery_routes())
            .provide(
                |r: &Resolved<'_>| -> Result<McpHttpSettings, ProvideError> {
                    let config = r.get::<Arc<Config>>()?;
                    Ok(McpHttpSettings::of(&config))
                },
            )
            .provide_sealed(repositories)
            .provide_sealed_after_governance(proxy_backends);
    }

    fn proxy_backends(r: &Resolved<'_>) -> Result<DynProxyBackendResolver, ProvideError> {
        let db = r.get::<DbPool>()?;
        let services = r.get::<ServicesView>()?;
        let config = r.get::<Arc<Config>>()?;
        let registry = RegistryService::new(
            r.get::<SystemAdmin>()?.id().clone(),
            services.clone(),
            Arc::clone(&config),
        );
        let executions =
            Arc::new(ToolUsageRepository::new(&db).with_audit_spans(
                r.optional::<systemprompt_models::audit_spans::DynAuditSpanSink>(),
            ));
        let intent_claims = r.optional::<DynToolCallIntentClaims>();
        if intent_claims.is_none() {
            tracing::info!(
                "the ai member is not admitted: proxied MCP executions are recorded and scanned but not paired with a model intent"
            );
        }
        let limits = McpClientLimits::from(&services.config().ai.mcp.resilience);
        let client = McpClient::new(
            r.get::<Arc<TokenCache>>()?,
            DeploymentService::new(services),
            config,
            r.get::<Arc<dyn SecretLookup>>()?,
            limits,
        );
        Ok(Arc::new(McpProxyBackends::new(
            registry,
            Arc::new(McpProxySessionRepository::new(&db)),
            Arc::new(client),
            AuditSinks {
                intent_claims: intent_claims
                    .map(|intents| IntentClaimService::new(intents, Arc::clone(&executions))),
                executions,
                ingest: r.get::<Arc<ArtifactIngest>>()?,
                background: r.tasks().clone(),
            },
        )))
    }

    fn repositories(r: &Resolved<'_>) -> Result<Arc<McpHttpRepositories>, ProvideError> {
        let db = r.get::<DbPool>()?;
        Ok(Arc::new(McpHttpRepositories {
            tool_usage: Arc::new(ToolUsageRepository::new(&db)),
        }))
    }
}

#[cfg(feature = "cli")]
mod commands {
    use std::sync::Arc;

    use systemprompt_extension::cli::{CommandClaim, CommandDecl, KernelGrant, parents};
    use systemprompt_extension::prelude::*;
    use systemprompt_mcp::services::McpServiceObserver;

    use crate::cli::McpCommands;

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.requires::<Arc<McpServiceObserver>>().command(
            CommandDecl::group_under::<parents::Plugins, McpCommands>()
                .requesting(&[KernelGrant::ServicesTree, KernelGrant::CallerSession])
                .claiming(&[CommandClaim::PreservesData]),
        );
    }
}
