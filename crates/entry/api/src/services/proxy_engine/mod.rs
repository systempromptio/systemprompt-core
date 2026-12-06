//! The API's [`ProxyEngine`]: one request through the agent or MCP proxy.
//!
//! The kernel seeds two late-bound engine handles, each conferred on the one
//! member its row names;
//! [`bind_dispatchers`](super::agent_dispatch::bind_dispatchers) binds each to
//! an [`ApiProxyEngine`] of its kind. The engine builds the proxy service over
//! the built context for every request, as the hand-mounted proxy routers do,
//! so the member holding the handle reads none of the values the forwarding
//! uses.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Request, State};
use systemprompt_extension::router::{DynProxyBackendResolver, ProxyEngine, ProxyFuture};
use systemprompt_runtime::AppContext;

use crate::kernel::{ProxyKind, ProxyService};

pub(crate) struct ApiProxyEngine {
    ctx: AppContext,
    kind: ProxyKind,
}

impl ApiProxyEngine {
    pub(crate) const fn new(ctx: AppContext, kind: ProxyKind) -> Self {
        Self { ctx, kind }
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

impl ProxyEngine for ApiProxyEngine {
    fn forward(&self, service_segment: String, rest: String, request: Request) -> ProxyFuture {
        let ctx = self.ctx.clone();
        let kind = self.kind;
        Box::pin(async move {
            let engine = proxy_service(&ctx);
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
