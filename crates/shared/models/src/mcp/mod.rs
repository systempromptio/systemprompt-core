//! MCP protocol metadata helpers.
//!
//! Non-wire MCP support types: server capabilities and UI/CSP config,
//! deployment descriptors, the registry trait,
//! server lifecycle state, and tool-result metadata.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const MCP_PROTOCOL_VERSION: &str = "2026-07-28";

#[cfg(feature = "mcp")]
pub mod apps;
pub mod capabilities;
#[cfg(feature = "mcp")]
pub mod client_profile;
pub mod connector;
pub mod deployment;
pub mod events;
pub mod execution_source;
pub mod execution_status;
mod external_auth;
pub mod registry;
pub mod registry_trait;
pub mod server;
mod settings;
pub mod step_metadata;
#[cfg(feature = "mcp")]
mod tool_result_metadata;
pub mod toolset;

#[cfg(feature = "mcp")]
pub use apps::{
    EXTENSION_ID, LATEST_PROTOCOL_VERSION, McpUiToolMeta, RESOURCE_MIME_TYPE, SizeChangedParams,
    UI_META_KEY, UiInitializeParams, UiMessageParams, UiMessageRole, UiMethod,
    ui_method_js_constants,
};
pub use capabilities::{
    MCP_APP_MIME_TYPE, McpAppsUiConfig, McpCspDomains, McpCspDomainsBuilder, McpExtensionId,
    McpResourceUiMeta, ToolVisibility, default_visibility, model_only_visibility,
    visibility_to_json,
};
#[cfg(feature = "mcp")]
pub use client_profile::ClientProfile;
pub use deployment::{
    Deployment, DeploymentConfig, ExternalAuth, McpServerType, OAuthRequirement, Settings,
    ToolMetadata, validate_child_env,
};
pub use events::{
    EVENT_HEADER_ANNOTATION, EVENTS_EXTENSION_ID, EventAudience, EventSubscription,
    MAX_EVENT_DATA_BYTES, ToolsetEvent, ToolsetEventType,
};
pub use execution_source::{Correlation, ExecutionSource, HookHostSource};
pub use execution_status::{McpToolExecutionStatus, UnknownMcpToolExecutionStatus};
pub use registry::RegistryConfig;
pub use registry_trait::{McpRegistry, McpServerState};
pub use server::{McpAuthState, McpServerConfig};
pub use step_metadata::STEP_META_KEY;
#[cfg(feature = "mcp")]
pub use tool_result_metadata::McpToolResultMetadata;
pub use toolset::{ResolvedAccess, ToolAccess, ToolsetRef};
