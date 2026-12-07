//! Read-side listings over the `services` registry for this instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{InstanceId, ServiceName, SpawnNonce};
use systemprompt_manifest::services::{ServiceModule, ServiceStatus};

use super::liveness::INSTANCE_DEAD_AFTER_SECS;
use super::model::{ServiceConfig, ServiceRow, into_configs};
use super::repo::ServiceRepository;
use crate::error::DatabaseResult;

impl ServiceRepository {
    pub async fn list_all_agent_service_names(&self) -> DatabaseResult<Vec<ServiceName>> {
        let rows = sqlx::query!(
            r#"SELECT name FROM services WHERE instance_id = $1 AND module_name = 'agent'"#,
            self.instance_id as _
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| ServiceName::new(r.name)).collect())
    }

    pub async fn list_mcp_services(&self) -> DatabaseResult<Vec<ServiceConfig>> {
        self.list_services_by_type(ServiceModule::Mcp).await
    }

    pub async fn list_all_running_services(&self) -> DatabaseResult<Vec<ServiceConfig>> {
        let rows = sqlx::query_as!(
            ServiceRow,
            r#"
            SELECT instance_id as "instance_id: InstanceId", name, module_name, status, pid,
                   spawn_nonce as "spawn_nonce: SpawnNonce", port, binary_mtime,
                   heartbeat_at::text as "heartbeat_at!",
                   created_at::text as "created_at!", updated_at::text as "updated_at!"
            FROM services
            WHERE instance_id = $1 AND status = $2
            ORDER BY name
            "#,
            self.instance_id as _,
            ServiceStatus::Running.as_str()
        )
        .fetch_all(&*self.pool)
        .await?;
        into_configs(rows)
    }

    pub async fn list_running_services_by_module(
        &self,
        module_name: ServiceModule,
    ) -> DatabaseResult<Vec<ServiceConfig>> {
        let rows = sqlx::query_as!(
            ServiceRow,
            r#"
            SELECT instance_id as "instance_id: InstanceId", name, module_name, status, pid,
                   spawn_nonce as "spawn_nonce: SpawnNonce", port, binary_mtime,
                   heartbeat_at::text as "heartbeat_at!",
                   created_at::text as "created_at!", updated_at::text as "updated_at!"
            FROM services
            WHERE instance_id = $1 AND module_name = $2 AND status = $3
            ORDER BY name
            "#,
            self.instance_id as _,
            module_name.as_str(),
            ServiceStatus::Running.as_str()
        )
        .fetch_all(&*self.pool)
        .await?;
        into_configs(rows)
    }

    pub async fn count_running_services(
        &self,
        module_name: ServiceModule,
    ) -> DatabaseResult<usize> {
        let row = sqlx::query!(
            r#"SELECT COUNT(*) as "count!" FROM services
               WHERE instance_id = $1 AND module_name = $2 AND status = $3"#,
            self.instance_id as _,
            module_name.as_str(),
            ServiceStatus::Running.as_str()
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(usize::try_from(row.count).unwrap_or(0))
    }

    pub async fn count_running_services_fleet(
        &self,
        module_name: ServiceModule,
    ) -> DatabaseResult<usize> {
        let row = sqlx::query!(
            r#"SELECT COUNT(DISTINCT s.name) as "count!" FROM services s
               JOIN instance_presence p ON p.instance_id = s.instance_id
               WHERE s.module_name = $1 AND s.status = $2
                 AND p.heartbeat_at
                     >= CURRENT_TIMESTAMP - make_interval(secs => $3::double precision)"#,
            module_name.as_str(),
            ServiceStatus::Running.as_str(),
            INSTANCE_DEAD_AFTER_SECS as f64
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(usize::try_from(row.count).unwrap_or(0))
    }

    pub async fn list_running_services_with_pid(&self) -> DatabaseResult<Vec<ServiceConfig>> {
        self.list_all_running_services().await
    }

    pub async fn list_services_by_type(
        &self,
        module_name: ServiceModule,
    ) -> DatabaseResult<Vec<ServiceConfig>> {
        let rows = sqlx::query_as!(
            ServiceRow,
            r#"
            SELECT instance_id as "instance_id: InstanceId", name, module_name, status, pid,
                   spawn_nonce as "spawn_nonce: SpawnNonce", port, binary_mtime,
                   heartbeat_at::text as "heartbeat_at!",
                   created_at::text as "created_at!", updated_at::text as "updated_at!"
            FROM services
            WHERE instance_id = $1 AND module_name = $2
            ORDER BY name
            "#,
            self.instance_id as _,
            module_name.as_str()
        )
        .fetch_all(&*self.pool)
        .await?;
        into_configs(rows)
    }
}
