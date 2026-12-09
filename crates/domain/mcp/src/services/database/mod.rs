//! Database-backed MCP service state.
//!
//! Registers and unregisters running servers, reconciles persisted state
//! against the live registry, and prunes stale or disabled service records.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod state;
pub mod sync;

use crate::McpServerConfig;
use crate::error::McpDomainResult;
use crate::services::registry::RegistryService;
use std::sync::Arc;
use std::time::Duration;
use systemprompt_config::paths::AppPaths;
use systemprompt_database::{Reaped, ServiceRepository};
use systemprompt_identifiers::{ServiceName, SpawnNonce};
use systemprompt_loader::subprocess::SpawnStamp;
use systemprompt_manifest::services::{ServiceModule, ServiceStatus};

// Why: `services.pid` is a signed column; a negative value is corrupt data
// and reads as "no pid" rather than a wrapped process id.
#[must_use]
pub fn stored_pid(pid: Option<i32>) -> Option<u32> {
    pid.and_then(|p| u32::try_from(p).ok())
}

#[derive(Debug, Clone)]
pub struct DatabaseService {
    service_repo: ServiceRepository,
    app_paths: Arc<AppPaths>,
    registry: RegistryService,
}

impl DatabaseService {
    pub const fn new(
        service_repo: ServiceRepository,
        app_paths: Arc<AppPaths>,
        registry: RegistryService,
    ) -> Self {
        Self {
            service_repo,
            app_paths,
            registry,
        }
    }

    pub fn app_paths(&self) -> &AppPaths {
        &self.app_paths
    }

    #[must_use]
    pub fn child_grace(&self) -> Duration {
        self.registry.config().shutdown.child_grace()
    }

    pub async fn recorded_stamp(&self, name: &ServiceName) -> McpDomainResult<SpawnStamp> {
        Ok(self
            .get_service_by_name(name)
            .await?
            .map_or(SpawnStamp::Unrecorded, |info| info.stamp))
    }

    pub async fn register_service(
        &self,
        config: &McpServerConfig,
        pid: u32,
        spawn_nonce: &SpawnNonce,
    ) -> McpDomainResult<ServiceName> {
        state::register_service(
            &self.service_repo,
            &self.app_paths,
            config,
            pid,
            spawn_nonce,
        )
        .await
    }

    pub async fn unregister_service(&self, service_name: &ServiceName) -> McpDomainResult<()> {
        state::unregister_service(&self.service_repo, service_name).await
    }

    pub async fn get_service_by_name(
        &self,
        name: &ServiceName,
    ) -> McpDomainResult<Option<ServiceInfo>> {
        state::get_service_by_name(&self.service_repo, name).await
    }

    pub async fn get_running_servers(&self) -> McpDomainResult<Vec<McpServerConfig>> {
        state::get_running_servers(&self.service_repo, &self.registry).await
    }

    pub async fn update_service_status(
        &self,
        name: &ServiceName,
        status: ServiceStatus,
    ) -> McpDomainResult<()> {
        self.service_repo
            .update_service_status(ServiceModule::Mcp, name, status)
            .await
            .map_err(Into::into)
    }

    pub async fn clear_service_pid(&self, name: &ServiceName) -> McpDomainResult<()> {
        self.service_repo
            .clear_service_pid(ServiceModule::Mcp, name)
            .await
            .map_err(Into::into)
    }

    pub async fn reap_stale_services(&self) -> McpDomainResult<Reaped> {
        sync::reap_stale_services(&self.service_repo).await
    }

    pub async fn sync_state(&self, servers: &[McpServerConfig]) -> McpDomainResult<()> {
        sync::sync_database_state(&self.service_repo, servers).await
    }

    pub async fn delete_disabled_services(
        &self,
        enabled_servers: &[McpServerConfig],
    ) -> McpDomainResult<usize> {
        sync::delete_disabled_services(&self.service_repo, enabled_servers, self.child_grace())
            .await
    }
}

#[derive(Debug, Clone)]
pub struct ServiceInfo {
    pub name: ServiceName,
    pub status: ServiceStatus,
    pub pid: Option<i32>,
    pub stamp: SpawnStamp,
    pub port: u16,
    pub binary_mtime: Option<i64>,
}
