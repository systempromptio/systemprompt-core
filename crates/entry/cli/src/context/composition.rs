//! The composition handles of the command context: the admitted composition,
//! the command registry and kernel, the cloud member's access and the server
//! launcher.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use anyhow::Context;
use systemprompt_extension::Admitted;
use systemprompt_extension::cli::DynCloudAccess;
use systemprompt_runtime::Kernel;

use super::CommandContext;
use crate::kernel::CommandRegistry;
use crate::server_launch::DynServerLauncher;

impl CommandContext {
    #[must_use]
    pub fn with_admitted(mut self, admitted: Option<Arc<Admitted>>) -> Self {
        self.admitted = admitted;
        self
    }

    #[must_use]
    pub fn with_registry(mut self, registry: Arc<CommandRegistry>) -> Self {
        self.registry = Some(registry);
        self
    }

    #[must_use]
    pub fn with_kernel(mut self, kernel: Arc<Kernel>) -> Self {
        self.kernel = tokio::sync::OnceCell::new_with(Some(kernel));
        self
    }

    pub fn admitted(&self) -> anyhow::Result<&Arc<Admitted>> {
        self.admitted
            .as_ref()
            .context("This command requires the admitted composition")
    }

    #[must_use]
    pub fn with_server_launcher(mut self, server: Option<DynServerLauncher>) -> Self {
        self.server = server;
        self
    }

    #[must_use]
    pub fn with_cloud_access(mut self, cloud: Option<DynCloudAccess>) -> Self {
        self.cloud = cloud;
        self
    }

    #[must_use]
    pub const fn cloud_access(&self) -> Option<&DynCloudAccess> {
        self.cloud.as_ref()
    }

    #[must_use]
    pub const fn server_launcher(&self) -> Option<&DynServerLauncher> {
        self.server.as_ref()
    }
}
