//! MCP server configuration, its authentication state, and path serde.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use systemprompt_identifiers::{McpServerId, ServiceName, UserId};

use crate::ai::ToolModelConfig;
use crate::auth::{AuthenticatedUser, Permission};
use crate::mcp::deployment::McpServerType;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    pub owner: UserId,
    pub server_type: McpServerType,
    pub binary: Option<String>,
    pub enabled: bool,
    pub display_in_web: bool,
    pub port: Option<u16>,
    #[serde(
        serialize_with = "serialize_path",
        deserialize_with = "deserialize_path"
    )]
    pub crate_path: PathBuf,
    pub display_name: String,
    pub description: String,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub schemas: Vec<super::deployment::SchemaDefinition>,
    pub oauth: super::deployment::OAuthRequirement,
    #[serde(default)]
    pub tools: HashMap<String, super::deployment::ToolMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_config: Option<ToolModelConfig>,
    #[serde(default)]
    pub env_vars: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<crate::subprocess::SecretGrant>,
    pub version: String,
    pub host: String,
    pub module_name: String,
    pub protocol: String,
    #[serde(default)]
    pub remote_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_auth: Option<super::deployment::ExternalAuth>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
}

fn serialize_path<S>(path: &Path, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    path.to_string_lossy().serialize(serializer)
}

fn deserialize_path<'de, D>(deserializer: D) -> Result<PathBuf, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    Ok(PathBuf::from(s))
}

impl McpServerConfig {
    #[must_use]
    pub fn server_id(&self) -> McpServerId {
        McpServerId::new(self.name.as_str())
    }

    #[must_use]
    pub fn service_name(&self) -> ServiceName {
        ServiceName::new(self.name.as_str())
    }

    pub fn endpoint(&self, api_server_url: &str) -> String {
        format!("{}/api/v1/mcp/{}/mcp", api_server_url, self.name)
    }

    pub fn call_url(&self, api_server_url: &str) -> String {
        if self.is_external() {
            self.remote_endpoint.clone()
        } else {
            self.endpoint(api_server_url)
        }
    }

    pub const fn is_internal(&self) -> bool {
        matches!(self.server_type, McpServerType::Internal)
    }

    pub const fn is_enabled_internal(&self) -> bool {
        self.enabled && self.is_internal()
    }

    pub const fn is_external(&self) -> bool {
        matches!(self.server_type, McpServerType::External)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum McpAuthState {
    Authenticated(AuthenticatedUser),
    Anonymous,
}

impl McpAuthState {
    pub const fn is_authenticated(&self) -> bool {
        matches!(self, Self::Authenticated(_))
    }

    pub const fn is_anonymous(&self) -> bool {
        matches!(self, Self::Anonymous)
    }

    pub const fn user(&self) -> Option<&AuthenticatedUser> {
        match self {
            Self::Authenticated(user) => Some(user),
            Self::Anonymous => None,
        }
    }

    pub fn has_permission(&self, permission: Permission) -> bool {
        match self {
            Self::Authenticated(user) => user.has_permission(permission),
            Self::Anonymous => permission == Permission::Anonymous,
        }
    }

    pub fn username(&self) -> String {
        match self {
            Self::Authenticated(user) => user.username.clone(),
            Self::Anonymous => "anonymous".to_owned(),
        }
    }
}
