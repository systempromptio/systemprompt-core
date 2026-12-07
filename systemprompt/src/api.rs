//! The HTTP API: the early server, the context middlewares, health and the
//! services refresh, and the CLI's server launcher over them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_api::routes::services::ServicesRefresh;
pub use systemprompt_api::services::server::{
    EarlyServer, HttpLoadSnapshot, bind_and_serve, http_load_snapshot,
};
pub use systemprompt_api::{
    A2AContextMiddleware, ContextExtractor, HealthChecker, HealthSummary, McpContextMiddleware,
    ModuleHealth, ProcessMonitor, PublicContextMiddleware, UserOnlyContextMiddleware, error,
};

#[cfg(feature = "cli")]
pub use launcher::ApiServerLauncher;

#[cfg(feature = "cli")]
mod launcher {
    use systemprompt_api::services::server::{EarlyServer, bind_and_serve, run_server};
    use systemprompt_cli::{BindRequest, BoundServer, ServerLauncher};
    use systemprompt_extension::cli::{BoxFuture, CommandError};
    use systemprompt_runtime::AppContext;
    use systemprompt_traits::StartupEventSender;

    /// The CLI's server launcher over this crate's early-bind listener and run
    /// loop.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct ApiServerLauncher;

    #[derive(Debug)]
    struct BoundApiServer(EarlyServer);

    impl ServerLauncher for ApiServerLauncher {
        fn bind(
            &self,
            request: BindRequest,
        ) -> BoxFuture<'_, Result<Box<dyn BoundServer>, CommandError>> {
            Box::pin(async move {
                let BindRequest {
                    addr,
                    events,
                    shutdown,
                    timings,
                } = request;
                let early = bind_and_serve(&addr, events, shutdown, timings)
                    .await
                    .map_err(CommandError::new)?;
                let bound: Box<dyn BoundServer> = Box::new(BoundApiServer(early));
                Ok(bound)
            })
        }
    }

    impl BoundServer for BoundApiServer {
        fn serve(
            self: Box<Self>,
            ctx: AppContext,
            events: Option<StartupEventSender>,
        ) -> BoxFuture<'static, Result<(), CommandError>> {
            Box::pin(async move {
                run_server(ctx, events, self.0)
                    .await
                    .map_err(CommandError::new)
            })
        }
    }
}
