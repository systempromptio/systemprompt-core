//! The kernel's proxy engine, conferred on the member that serves one proxy.
//!
//! The A2A and MCP proxies forward a request with credentials, keys and
//! registries only the kernel holds (the token authority, the signing keys,
//! the services state, the held-call ledger). A member that serves a proxy's
//! routes holds no such value: it holds [`AgentProxyEngine`] or
//! [`McpProxyEngine`], each a late-bound handle to the kernel's
//! [`ProxyEngine`], sealed into the kernel state and conferred on one member
//! by its own row (`agent-proxy-engine`, `mcp-proxy-engine`). The handle
//! exposes one operation, [`AgentProxyEngine::forward`]: hand over the service
//! segment, the rest of the path and the request, get the response. An
//! unbound handle answers `503`, so a proxy route never forwards through
//! anything but the kernel's engine.
//!
//! The MCP engine answers two paths itself rather than forwarding them: a
//! service's protected-resource and authorization-server metadata, handed
//! over as [`MCP_PROTECTED_RESOURCE`] and [`MCP_AUTHORIZATION_SERVER`]. Both
//! read the MCP registry and the runtime configuration, which only the kernel
//! holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::pin::Pin;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use systemprompt_models::LateRead;

pub type ProxyFuture = Pin<Box<dyn Future<Output = Response> + Send>>;

pub const MCP_PROTECTED_RESOURCE: &str = "mcp/.well-known/oauth-protected-resource";
pub const MCP_AUTHORIZATION_SERVER: &str = "mcp/.well-known/oauth-authorization-server";

/// The kernel's forwarding of one request to the service its first path
/// segment names, the rest of the path appended (empty for none).
pub trait ProxyEngine: Send + Sync {
    fn forward(&self, service_segment: String, rest: String, request: Request) -> ProxyFuture;
}

fn forward_through(
    cell: &LateRead<dyn ProxyEngine>,
    service_segment: String,
    rest: String,
    request: Request,
) -> ProxyFuture {
    match cell.get() {
        Some(engine) => engine.forward(service_segment, rest, request),
        None => Box::pin(async { StatusCode::SERVICE_UNAVAILABLE.into_response() }),
    }
}

/// The A2A proxy's handle to the kernel's engine, conferred on the member
/// that serves the agent proxy routes.
#[derive(Clone, Debug)]
pub struct AgentProxyEngine(LateRead<dyn ProxyEngine>);

impl AgentProxyEngine {
    #[must_use]
    pub const fn new(cell: LateRead<dyn ProxyEngine>) -> Self {
        Self(cell)
    }

    pub fn forward(&self, service_segment: String, rest: String, request: Request) -> ProxyFuture {
        forward_through(&self.0, service_segment, rest, request)
    }
}

/// The MCP proxy's handle to the kernel's engine, conferred on the member
/// that serves the MCP proxy routes.
#[derive(Clone, Debug)]
pub struct McpProxyEngine(LateRead<dyn ProxyEngine>);

impl McpProxyEngine {
    #[must_use]
    pub const fn new(cell: LateRead<dyn ProxyEngine>) -> Self {
        Self(cell)
    }

    pub fn forward(&self, service_segment: String, rest: String, request: Request) -> ProxyFuture {
        forward_through(&self.0, service_segment, rest, request)
    }
}
