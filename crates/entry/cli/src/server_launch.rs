//! The server-launch contract: how `infra services serve` binds and runs the
//! HTTP server without linking it.
//!
//! The CLI defines [`ServerLauncher`] and [`BoundServer`]; the binary's
//! composition supplies the implementation over the API crate through
//! [`run_composed`](crate::run_composed). A binary composed without a server
//! refuses `infra services serve` with [`ServerLaunchError::NotLinked`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::cli::{BoxFuture, CommandError};
use systemprompt_manifest::profile::ShutdownConfig;
use systemprompt_runtime::{AppContext, ShutdownRequest};
use systemprompt_traits::StartupEventSender;

/// What binding the server's listener needs: the address, the startup event
/// channel, the shutdown request it drains on and the drain windows.
#[derive(Debug, Clone)]
pub struct BindRequest {
    pub addr: String,
    pub events: Option<StartupEventSender>,
    pub shutdown: ShutdownRequest,
    pub timings: ShutdownConfig,
}

/// Binds the HTTP server's listener before the application context is built,
/// so health probes are answered while bootstrap runs.
pub trait ServerLauncher: Send + Sync {
    fn bind(
        &self,
        request: BindRequest,
    ) -> BoxFuture<'_, Result<Box<dyn BoundServer>, CommandError>>;
}

/// A bound listener that serves the full router over a built application
/// context until shutdown.
pub trait BoundServer: Send {
    fn serve(
        self: Box<Self>,
        ctx: AppContext,
        events: Option<StartupEventSender>,
    ) -> BoxFuture<'static, Result<(), CommandError>>;
}

pub type DynServerLauncher = Arc<dyn ServerLauncher>;

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum ServerLaunchError {
    #[error("this binary links no API server; `infra services serve` cannot run")]
    NotLinked,
}
