//! The MCP HTTP surface.
//!
//! [`crate::extension::McpHttpExtension`] contributes four route sets:
//! [`registry_routes`], [`executions_routes`] (the tool-execution lookup
//! under `/api/v1/mcp/executions`; see [`executions`]), and the MCP proxy and
//! its discovery document at `/api/v1/mcp` ([`proxy_routes`]).
//!
//! `GET /api/v1/mcp/registry` lists the enabled MCP servers with the endpoint
//! a client connects to, behind the public gate with a public request
//! context, under the `mcp_registry` rate-limit scope and budget with the
//! default body limit, in the MCP-and-stream role group; an anonymous caller
//! sees each server's name, description and endpoint only. The handler
//! reads the MCP server registry the `mcp` member provides
//! (`Arc<dyn McpRegistryProvider>`).
//!
//! The base is nested in the member's own `/api/v1/mcp` namespace, where the
//! MCP proxy serves `/{service_name}/...` and receives callers' bearer tokens.
//! The conferral pins the set to `GET /` and the reserved entry holds
//! `/api/v1/mcp/registry` exactly, so the set answers that one path and no
//! other path under `/api/v1/mcp`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod executions;
pub mod proxy;
pub mod proxy_routes;
pub mod registry;

use std::sync::Arc;

use axum::http::Method;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_mcp::repository::ToolUsageRepository;
use systemprompt_traits::McpRegistryProvider;

pub use executions::{
    ExecutionsState, ToolExecutionResponse, executions_router, executions_routes,
};
pub use registry::{McpPublicServer, McpRegistryServer, handle_mcp_registry};

const SPEC: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("mcp_registry", RateBudget::McpRegistry),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the MCP registry route.
#[derive(Clone)]
pub struct McpRegistryState {
    registry: Arc<dyn McpRegistryProvider>,
}

impl std::fmt::Debug for McpRegistryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpRegistryState").finish_non_exhaustive()
    }
}

impl McpRegistryState {
    #[must_use]
    pub fn new(registry: Arc<dyn McpRegistryProvider>) -> Self {
        Self { registry }
    }
}

impl FromState for McpRegistryState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self::new(r.get::<Arc<dyn McpRegistryProvider>>()?))
    }
}

#[must_use]
pub fn registry_routes() -> RouteSet {
    RouteSet::at::<McpRegistryState>(
        BasePath::Api(ApiBase::McpRegistry),
        RouteGroup::McpAndStream,
    )
    .route(Method::GET, "/", handle_mcp_registry, SPEC)
    .build()
}

/// The repositories the `mcp-http` routes read, built in the member's
/// provide fn: the tool-execution ledger.
#[derive(Debug, Clone)]
pub struct McpHttpRepositories {
    pub tool_usage: Arc<ToolUsageRepository>,
}
