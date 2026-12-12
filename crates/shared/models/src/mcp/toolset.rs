//! Declared toolsets and per-tool access for one MCP server.
//!
//! A [`ToolsetRef`] names a toolset compiled into the binary (registered
//! through `systemprompt-mcp-host`'s `submit_toolset!`) that a deployment
//! hosts. A [`ToolAccess`] narrows who may see and call a tool: it is satisfied
//! when the caller holds any listed scope, any listed role, or any listed
//! group.
//!
//! Access resolves most specific first: a tool's own `access`, then the
//! `access` of the toolset that serves it, then the server's `oauth.scopes`
//! (already enforced for every request by RBAC). [`ResolvedAccess`] is that
//! decision, and [`ResolvedAccess::permits`] judges one caller against it.
//!
//! A tool whose own `access.scopes` lists `admin:member` is in the
//! member-admin class ([`Deployment::admits_admin_member`]): it admits a
//! caller holding `admin` or `admin:member`. The scope names single tools, so
//! a toolset's `access` or the server's `oauth.scopes` may not list it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::deployment::{Deployment, McpServerType};
use crate::auth::{AuthenticatedUser, Permission};
use crate::errors::{ServicesValidationError, ValidationSubject};

/// A toolset a deployment hosts, by the id its factory registers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolsetRef {
    pub id: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<ToolAccess>,
}

const fn default_enabled() -> bool {
    true
}

/// Who may see and call a tool; any one match grants access.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolAccess {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<Permission>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
}

impl ToolAccess {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.scopes.is_empty() && self.roles.is_empty() && self.groups.is_empty()
    }

    #[must_use]
    pub const fn needs_groups(&self) -> bool {
        !self.groups.is_empty()
    }

    #[must_use]
    pub fn permits(&self, user: Option<&AuthenticatedUser>, groups: &[String]) -> bool {
        let Some(user) = user else {
            return false;
        };
        let scope_match = self
            .scopes
            .iter()
            .any(|required| user.permissions.iter().any(|held| held.grants(required)));
        let role_match = self.roles.iter().any(|role| user.roles.contains(role));
        let group_match = self.groups.iter().any(|group| groups.contains(group));
        scope_match || role_match || group_match
    }
}

/// Where a tool's effective access came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedAccess<'a> {
    Tool(&'a ToolAccess),
    Toolset(&'a ToolAccess),
    Server,
}

impl<'a> ResolvedAccess<'a> {
    #[must_use]
    pub const fn resolve(tool: Option<&'a ToolAccess>, toolset: Option<&'a ToolAccess>) -> Self {
        match (tool, toolset) {
            (Some(access), _) => Self::Tool(access),
            (None, Some(access)) => Self::Toolset(access),
            (None, None) => Self::Server,
        }
    }

    #[must_use]
    pub const fn access(&self) -> Option<&'a ToolAccess> {
        match *self {
            Self::Tool(access) | Self::Toolset(access) => Some(access),
            Self::Server => None,
        }
    }

    #[must_use]
    pub fn needs_groups(&self) -> bool {
        self.access().is_some_and(ToolAccess::needs_groups)
    }

    #[must_use]
    pub fn permits(&self, user: Option<&AuthenticatedUser>, groups: &[String]) -> bool {
        self.access()
            .is_none_or(|access| access.permits(user, groups))
    }
}

impl Deployment {
    #[must_use]
    pub const fn is_enabled_internal(&self) -> bool {
        self.enabled && matches!(self.server_type, McpServerType::Internal)
    }

    #[must_use]
    pub fn admits_admin_member(&self, tool: &str) -> bool {
        self.tools
            .get(tool)
            .and_then(|meta| meta.access.as_ref())
            .is_some_and(|access| access.scopes.contains(&Permission::AdminMember))
    }

    pub(super) fn validate_admin_member(&self, name: &str) -> Result<(), ServicesValidationError> {
        let on_server = self.oauth.scopes.contains(&Permission::AdminMember);
        let on_toolset = self.toolsets.iter().find(|toolset| {
            toolset
                .access
                .as_ref()
                .is_some_and(|access| access.scopes.contains(&Permission::AdminMember))
        });
        if on_server {
            return Err(ServicesValidationError::invalid_field(
                ValidationSubject::named("MCP server", name),
                "oauth.scopes lists admin:member; that scope names single tools, declare it \
                 under tools.<name>.access.scopes.",
            ));
        }
        if let Some(toolset) = on_toolset {
            return Err(ServicesValidationError::invalid_field(
                ValidationSubject::named("MCP server", name),
                format!(
                    "toolset '{}' lists admin:member in its access; that scope names single \
                     tools, declare it under tools.<name>.access.scopes.",
                    toolset.id
                ),
            ));
        }
        Ok(())
    }

    pub(super) fn validate_toolsets(&self, name: &str) -> Result<(), ServicesValidationError> {
        if self.toolsets.is_empty() {
            return Ok(());
        }
        if !matches!(self.server_type, McpServerType::Internal) {
            return Err(ServicesValidationError::invalid_field(
                ValidationSubject::named("MCP server", name),
                "toolsets are only valid on internal servers.",
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for toolset in &self.toolsets {
            if toolset.id.trim().is_empty() {
                return Err(ServicesValidationError::invalid_field(
                    ValidationSubject::named("MCP server", name),
                    "a toolset entry has an empty id.",
                ));
            }
            if !seen.insert(toolset.id.as_str()) {
                return Err(ServicesValidationError::invalid_field(
                    ValidationSubject::named("MCP server", name),
                    format!("toolset '{}' is listed twice.", toolset.id),
                ));
            }
            if toolset.access.as_ref().is_some_and(ToolAccess::is_empty) {
                return Err(ServicesValidationError::invalid_field(
                    ValidationSubject::named("MCP server", name),
                    format!(
                        "toolset '{}' declares an empty access block; list \
                     scopes, roles or groups, or remove it.",
                        toolset.id
                    ),
                ));
            }
        }
        for (tool, meta) in &self.tools {
            if meta.access.as_ref().is_some_and(ToolAccess::is_empty) {
                return Err(ServicesValidationError::invalid_field(
                    ValidationSubject::named("MCP server", name),
                    format!(
                        "tool '{tool}' declares an empty access block; list \
                     scopes, roles or groups, or remove it."
                    ),
                ));
            }
        }
        Ok(())
    }

    pub fn enabled_toolsets(&self) -> impl Iterator<Item = &ToolsetRef> {
        self.toolsets.iter().filter(|toolset| toolset.enabled)
    }
}
