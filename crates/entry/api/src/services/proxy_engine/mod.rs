//! The API's [`ProxyEngine`]: one request through the agent or MCP proxy.
//!
//! The kernel seeds two late-bound engine handles, each conferred on the one
//! member its row names;
//! [`bind_dispatchers`](super::agent_dispatch::bind_dispatchers) binds each to
//! an [`ApiProxyEngine`] of its kind. The engine builds the proxy service over
//! the built context once, when it is bound, so every request shares its
//! client pool, process-owner cache and hand-over waits, and the member
//! holding the handle reads none of the values the forwarding uses. The MCP
//! engine answers a service's protected-resource and authorization-server
//! metadata itself (`mcp_discovery`) when the member hands over
//! [`MCP_PROTECTED_RESOURCE`] or [`MCP_AUTHORIZATION_SERVER`] as the rest of
//! the path.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod mcp_discovery;

use axum::extract::{Path, Request, State};
use axum::response::{IntoResponse, Response};
use systemprompt_extension::router::{
    DynProxyBackendResolver, MCP_AUTHORIZATION_SERVER, MCP_PROTECTED_RESOURCE, ProxyEngine,
    ProxyFuture,
};
use systemprompt_runtime::AppContext;

use crate::kernel::{ApiHttpError, ProxyKind, ProxyService};

pub(crate) struct ApiProxyEngine {
    ctx: AppContext,
    kind: ProxyKind,
    service: ProxyService,
}

impl ApiProxyEngine {
    pub(crate) fn new(ctx: AppContext, kind: ProxyKind) -> Self {
        let service = proxy_service(&ctx);
        Self { ctx, kind, service }
    }
}

impl std::fmt::Debug for ApiProxyEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiProxyEngine")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

fn proxy_service(ctx: &AppContext) -> ProxyService {
    ctx.kernel()
        .state()
        .find::<DynProxyBackendResolver>()
        .cloned()
        .map_or_else(ProxyService::new, |backends| {
            ProxyService::new().with_mcp_backends(backends)
        })
}

fn answered(document: Result<Response, ApiHttpError>) -> Response {
    document.unwrap_or_else(IntoResponse::into_response)
}

impl ProxyEngine for ApiProxyEngine {
    fn forward(&self, service_segment: String, rest: String, request: Request) -> ProxyFuture {
        let ctx = self.ctx.clone();
        let kind = self.kind;
        let engine = self.service.clone();
        Box::pin(async move {
            if kind == ProxyKind::Mcp && rest == MCP_PROTECTED_RESOURCE {
                return answered(mcp_discovery::protected_resource(&ctx, service_segment).await);
            }
            if kind == ProxyKind::Mcp && rest == MCP_AUTHORIZATION_SERVER {
                return answered(mcp_discovery::authorization_server(&ctx));
            }
            let target = Path((service_segment, rest));
            match kind {
                ProxyKind::Agent => {
                    engine
                        .handle_agent_request_with_path(target, State(ctx), request)
                        .await
                },
                ProxyKind::Mcp => {
                    engine
                        .handle_mcp_request_with_path(target, State(ctx), request)
                        .await
                },
            }
        })
    }
}
