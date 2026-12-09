//! Async repository over the `services` registry table.
//!
//! Rows are keyed by `(instance_id, module_name, name)`, so an agent and an
//! MCP server may share a name, and every statement on one row names its
//! module. Every replica registers, judges
//! and reaps only the processes it spawned itself. The single cross-instance
//! statement is `delete_dead_instances` (in `maintenance`), which reaps rows
//! whose heartbeat stopped, so a replica that vanished without cleanup is
//! garbage-collected by the scheduler rather than by the next node to boot.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_identifiers::{InstanceId, ServiceName, SpawnNonce};
use systemprompt_manifest::services::{ServiceModule, ServiceStatus};

use super::model::{CreateServiceInput, ServiceConfig, ServiceRow, UpsertServiceProcessInput};
use crate::DbPool;
use crate::error::DatabaseResult;

#[derive(Debug, Clone)]
pub struct ServiceRepository {
    pub(super) pool: Arc<PgPool>,
    pub(super) write_pool: Arc<PgPool>,
    pub(super) session_pool: Arc<PgPool>,
    pub(super) instance_id: InstanceId,
}

impl ServiceRepository {
    pub fn new(db: &DbPool, instance_id: InstanceId) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        let session_pool = db.session_pool();
        Self {
            pool,
            write_pool,
            session_pool,
            instance_id,
        }
    }

    pub const fn instance_id(&self) -> &InstanceId {
        &self.instance_id
    }

    pub async fn find_service_by_name(
        &self,
        module: ServiceModule,
        name: &ServiceName,
    ) -> DatabaseResult<Option<ServiceConfig>> {
        let row = sqlx::query_as!(
            ServiceRow,
            r#"
            SELECT instance_id as "instance_id: InstanceId", name, module_name, status, pid,
                   spawn_nonce as "spawn_nonce: SpawnNonce", port, binary_mtime,
                   heartbeat_at::text as "heartbeat_at!",
                   created_at::text as "created_at!", updated_at::text as "updated_at!"
            FROM services
            WHERE instance_id = $1 AND module_name = $3 AND name = $2
            "#,
            self.instance_id as _,
            name as _,
            module.as_str()
        )
        .fetch_optional(&*self.pool)
        .await?;
        row.map(ServiceRow::into_config).transpose()
    }

    pub async fn create_service(&self, input: CreateServiceInput<'_>) -> DatabaseResult<()> {
        let port_i32 = i32::from(input.port);
        sqlx::query!(
            r#"
            INSERT INTO services (instance_id, name, module_name, status, port, binary_mtime)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (instance_id, module_name, name) DO UPDATE SET
              status = EXCLUDED.status,
              port = EXCLUDED.port,
              binary_mtime = EXCLUDED.binary_mtime,
              heartbeat_at = CURRENT_TIMESTAMP,
              updated_at = CURRENT_TIMESTAMP
            "#,
            self.instance_id as _,
            input.name as _,
            input.module_name.as_str(),
            input.status.as_str(),
            port_i32,
            input.binary_mtime
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_service_process(
        &self,
        input: UpsertServiceProcessInput<'_>,
    ) -> DatabaseResult<()> {
        let port_i32 = i32::from(input.port);
        sqlx::query!(
            r#"
            INSERT INTO services (instance_id, name, module_name, pid, spawn_nonce, port, status, updated_at)
            VALUES ($1, $2, $3, $4, $7, $5, $6, CURRENT_TIMESTAMP)
            ON CONFLICT (instance_id, module_name, name) DO UPDATE SET
              pid = EXCLUDED.pid,
              spawn_nonce = EXCLUDED.spawn_nonce,
              port = EXCLUDED.port,
              status = EXCLUDED.status,
              heartbeat_at = CURRENT_TIMESTAMP,
              updated_at = CURRENT_TIMESTAMP
            "#,
            self.instance_id as _,
            input.name as _,
            input.module_name.as_str(),
            input.pid,
            port_i32,
            input.status.as_str(),
            input.spawn_nonce as _
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn update_service_status(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
        status: ServiceStatus,
    ) -> DatabaseResult<()> {
        sqlx::query!(
            r#"UPDATE services SET status = $1, updated_at = CURRENT_TIMESTAMP
               WHERE instance_id = $2 AND name = $3 AND module_name = $4"#,
            status.as_str(),
            self.instance_id as _,
            service_name as _,
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn delete_service(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
    ) -> DatabaseResult<()> {
        sqlx::query!(
            r#"DELETE FROM services WHERE instance_id = $1 AND name = $2 AND module_name = $3"#,
            self.instance_id as _,
            service_name as _,
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn update_service_pid(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
        pid: i32,
        spawn_nonce: &SpawnNonce,
    ) -> DatabaseResult<()> {
        sqlx::query!(
            r#"UPDATE services SET pid = $1, spawn_nonce = $4, updated_at = CURRENT_TIMESTAMP
               WHERE instance_id = $2 AND name = $3 AND module_name = $5"#,
            pid,
            self.instance_id as _,
            service_name as _,
            spawn_nonce as _,
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn update_service_port(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
        port: u16,
    ) -> DatabaseResult<()> {
        let port_i32 = i32::from(port);
        sqlx::query!(
            r#"UPDATE services SET port = $1, updated_at = CURRENT_TIMESTAMP
               WHERE instance_id = $2 AND name = $3 AND module_name = $4"#,
            port_i32,
            self.instance_id as _,
            service_name as _,
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn clear_service_pid(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
    ) -> DatabaseResult<()> {
        sqlx::query!(
            r#"UPDATE services SET pid = NULL, spawn_nonce = NULL, updated_at = CURRENT_TIMESTAMP
               WHERE instance_id = $1 AND name = $2 AND module_name = $3"#,
            self.instance_id as _,
            service_name as _,
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn mark_service_crashed(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
    ) -> DatabaseResult<()> {
        sqlx::query!(
            r#"UPDATE services SET status = $3, pid = NULL, spawn_nonce = NULL, updated_at = CURRENT_TIMESTAMP
               WHERE instance_id = $1 AND name = $2 AND module_name = $4"#,
            self.instance_id as _,
            service_name as _,
            ServiceStatus::Error.as_str(),
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn update_service_stopped(
        &self,
        module: ServiceModule,
        service_name: &ServiceName,
    ) -> DatabaseResult<()> {
        sqlx::query!(
            r#"UPDATE services SET status = $3, pid = NULL, spawn_nonce = NULL, updated_at = CURRENT_TIMESTAMP
               WHERE instance_id = $1 AND name = $2 AND module_name = $4"#,
            self.instance_id as _,
            service_name as _,
            ServiceStatus::Stopped.as_str(),
            module.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }
}
