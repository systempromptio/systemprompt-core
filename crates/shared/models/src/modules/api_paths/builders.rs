//! The paths built from an identifier: a tenant's routes, an MCP server's
//! endpoint, an OAuth client's location and an agent's card and endpoint.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::ApiPaths;
use systemprompt_identifiers::{AgentName, ClientId, ContentHash, PluginId, TenantId};

impl ApiPaths {
    #[must_use]
    pub fn is_otel(path: &str) -> bool {
        Self::in_family(path, Self::OTEL)
    }

    #[must_use]
    pub fn is_mcp(path: &str) -> bool {
        Self::in_family(path, Self::MCP)
    }

    #[must_use]
    pub fn is_public_hook(path: &str) -> bool {
        path.len() > Self::PUBLIC_HOOKS.len() + 1 && Self::in_family(path, Self::PUBLIC_HOOKS)
    }

    fn in_family(path: &str, base: &str) -> bool {
        path == base
            || path
                .strip_prefix(base)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    #[must_use]
    pub fn mcp_server_slug(path: &str) -> Option<&str> {
        let rest = path.strip_prefix(Self::MCP)?.strip_prefix('/')?;
        let slug = rest.split('/').next()?;
        (!slug.is_empty()).then_some(slug)
    }

    #[must_use]
    pub fn gateway_relative(path: &'static str) -> &'static str {
        path.strip_prefix(Self::GATEWAY_BASE).unwrap_or(path)
    }

    #[must_use]
    pub fn admin_relative(path: &'static str) -> &'static str {
        path.strip_prefix(Self::ADMIN_BASE).unwrap_or(path)
    }

    #[must_use]
    pub fn api_v1_relative(path: &'static str) -> &'static str {
        path.strip_prefix(Self::API_V1).unwrap_or(path)
    }

    pub fn bridge_plugin_file(plugin_id: &PluginId, relative_path: &str) -> String {
        format!(
            "{}/{}/{relative_path}",
            Self::BRIDGE_PLUGINS,
            plugin_id.as_str()
        )
    }

    pub fn bridge_drive_blob(sha256: &ContentHash) -> String {
        format!("{}/{}", Self::BRIDGE_DRIVE_BLOB, sha256.as_str())
    }

    pub fn bridge_plugin_archive(plugin_id: &PluginId, sha256: &str) -> String {
        format!(
            "{}/{}/archive/{sha256}",
            Self::BRIDGE_PLUGINS,
            plugin_id.as_str()
        )
    }

    pub fn bridge_download(platform: &str) -> String {
        format!("{}/{platform}", Self::BRIDGE_DOWNLOAD)
    }

    pub fn harness_download(platform: &str) -> String {
        format!("{}/{platform}", Self::HARNESS_DOWNLOAD)
    }

    pub fn otel_under(base_url: &str) -> String {
        format!("{}{}", base_url.trim_end_matches('/'), Self::OTEL)
    }

    pub fn tenant(tenant_id: &TenantId) -> String {
        format!("{}/{}", Self::CLOUD_TENANTS, tenant_id.as_str())
    }

    pub fn tenant_status(tenant_id: &TenantId) -> String {
        format!("{}/{}/status", Self::CLOUD_TENANTS, tenant_id.as_str())
    }

    pub fn tenant_registry_token(tenant_id: &TenantId) -> String {
        format!(
            "{}/{}/registry-token",
            Self::CLOUD_TENANTS,
            tenant_id.as_str()
        )
    }

    pub fn tenant_deploy(tenant_id: &TenantId) -> String {
        format!("{}/{}/deploy", Self::CLOUD_TENANTS, tenant_id.as_str())
    }

    pub fn tenant_secrets(tenant_id: &TenantId) -> String {
        format!("{}/{}/secrets", Self::CLOUD_TENANTS, tenant_id.as_str())
    }

    pub fn tenant_rotate_credentials(tenant_id: &TenantId) -> String {
        format!(
            "{}/{}/rotate-credentials",
            Self::CLOUD_TENANTS,
            tenant_id.as_str()
        )
    }

    pub fn mcp_server_endpoint(server_name: &str) -> String {
        format!("{}/{}/mcp", Self::MCP_BASE, server_name)
    }

    pub fn oauth_client_location(client_id: &ClientId) -> String {
        format!("{}/{}", Self::OAUTH_CLIENTS, client_id.as_str())
    }

    pub fn wellknown_agent_card_named(agent_name: &str) -> String {
        format!("{}/{}", Self::WELLKNOWN_AGENT_CARDS, agent_name)
    }

    pub fn agent_endpoint(agent_name: &AgentName) -> String {
        format!("{}/{}/", Self::AGENTS_BASE, agent_name.as_str())
    }
}
