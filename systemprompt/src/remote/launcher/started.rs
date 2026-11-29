//! A started role: the standard streams the pump takes, and the guard that
//! waits for its exit, drops its cgroup leaf and revokes its token, and says
//! when the revocation failed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use async_trait::async_trait;
use systemprompt_agent_runs::credentials::{RunCredentialService, RunCredentials};
use systemprompt_agent_runs::remote::{RoleGuard, RoleNotRevoked};
use systemprompt_engine::environment::sandbox::{CgroupLeaf, ConfinedProcess};

const FINISH_GRACE: Duration = Duration::from_secs(10);

pub(super) struct RoleStreams {
    pub(super) stdout: tokio::process::ChildStdout,
    pub(super) stdin: tokio::process::ChildStdin,
}

pub(super) struct HeadlessGuard {
    pub(super) process: Option<ConfinedProcess>,
    pub(super) leaf: Option<CgroupLeaf>,
    pub(super) credentials: RunCredentials,
    pub(super) issuer: RunCredentialService,
}

#[async_trait]
impl RoleGuard for HeadlessGuard {
    async fn finish(mut self: Box<Self>) -> Result<(), RoleNotRevoked> {
        if let Some(mut process) = self.process.take() {
            match tokio::time::timeout(FINISH_GRACE, process.wait()).await {
                Ok(Ok(status)) => tracing::debug!(%status, "remote role exited"),
                Ok(Err(error)) => tracing::warn!(%error, "remote role exit not read"),
                Err(_elapsed) => tracing::warn!("remote role outlived its grace; killed"),
            }
        }
        drop(self.leaf.take());
        self.issuer
            .revoke(&self.credentials)
            .await
            .map_err(|error| RoleNotRevoked(Box::new(error)))
    }
}
