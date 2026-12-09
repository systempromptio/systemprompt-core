//! Proxy-level health checks for MCP servers (port probe + MCP connect).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::McpDomainResult;
use crate::services::health_probe::HealthProbe;
use std::time::Duration;
use systemprompt_database::ServiceRepository;
use systemprompt_identifiers::ServiceName;
use systemprompt_manifest::services::{ServiceModule, ServiceStatus};
use tokio::net::TcpStream;

#[derive(Debug)]
pub struct ProxyHealthCheck {
    service_repo: ServiceRepository,
    probe: HealthProbe,
}

impl ProxyHealthCheck {
    pub const fn new(service_repo: ServiceRepository, probe: HealthProbe) -> Self {
        Self {
            service_repo,
            probe,
        }
    }

    pub async fn can_route_traffic(
        &self,
        service_name: &ServiceName,
        port: u16,
    ) -> McpDomainResult<bool> {
        let Some(service) = self
            .service_repo
            .find_service_by_name(ServiceModule::Mcp, service_name)
            .await?
        else {
            return Ok(false);
        };

        if service.status != ServiceStatus::Running {
            return Ok(false);
        }

        if !Self::is_port_responsive(port).await {
            self.service_repo
                .update_service_status(ServiceModule::Mcp, service_name, ServiceStatus::Stopped)
                .await?;
            return Ok(false);
        }

        if !self.can_connect_mcp(service_name, port).await {
            self.service_repo
                .update_service_status(ServiceModule::Mcp, service_name, ServiceStatus::Error)
                .await?;
            return Ok(false);
        }

        Ok(true)
    }

    async fn is_port_responsive(port: u16) -> bool {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        tokio::time::timeout(Duration::from_millis(100), TcpStream::connect(addr))
            .await
            .is_ok_and(|connected| connected.is_ok())
    }

    async fn can_connect_mcp(&self, service_name: &ServiceName, port: u16) -> bool {
        use crate::services::client::validate_hosted_service;

        tokio::time::timeout(
            Duration::from_millis(500),
            validate_hosted_service(service_name, "127.0.0.1", port, &self.probe),
        )
        .await
        .is_ok_and(|result| result.success)
    }

    pub async fn list_routable_services(&self) -> McpDomainResult<Vec<RoutableService>> {
        let running_services = self.service_repo.list_all_running_services().await?;

        let mut routable = Vec::new();

        for service in running_services {
            let port = Self::parse_port_from_service(&service);
            if Self::is_port_responsive(port).await {
                routable.push(RoutableService {
                    name: service.name,
                    port,
                    pid: service.pid,
                    health: "healthy".to_owned(),
                });
            } else {
                self.service_repo
                    .update_service_status(
                        service.module_name,
                        &service.name,
                        ServiceStatus::Stopped,
                    )
                    .await?;
            }
        }

        Ok(routable)
    }

    const fn parse_port_from_service(service: &systemprompt_database::ServiceConfig) -> u16 {
        service.port as u16
    }
}

#[derive(Debug, Clone)]
pub struct RoutableService {
    pub name: ServiceName,
    pub port: u16,
    pub pid: Option<i32>,
    pub health: String,
}
