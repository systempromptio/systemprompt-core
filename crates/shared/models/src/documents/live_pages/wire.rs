//! The request and answer bodies of the live-page routes.
//!
//! `GET .../permissions` answers [`LivePagePermissions`]: the manifest, the
//! version the viewer loaded (a publish's base), whether the viewer may edit,
//! who the viewer is, a state per scope (`mcp:<server>` for each declared
//! server, `mcp` for all of them, `artifact` and `user` when declared) and
//! each declared server by the name the viewer is shown. `POST` takes a
//! [`DecideRequest`]. A call is a [`CallRequest`], an approval of one write
//! an [`ApproveRequest`] answered by an [`ApprovalGrant`], and a republish a
//! [`PublishRequest`] answered by [`Published`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
// JSON: MCP-protocol boundary, a tool's arguments are schema-less.
use serde_json::Value;
use systemprompt_identifiers::{DocumentRevisionId, McpServerId, McpToolName, UserId};

use super::cache::CacheOption;
use super::manifest::Capabilities;

/// A viewer's standing decision for one scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentState {
    Prompt,
    Granted,
    Denied,
}

/// What a viewer decides for a scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentDecision {
    Granted,
    Denied,
}

/// `POST .../permissions`: `mcp` or `mcp:<server>` and the decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecideRequest {
    pub scope: String,
    pub decision: ConsentDecision,
}

/// A declared server and the name its viewer is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerName {
    pub id: McpServerId,
    pub name: String,
}

/// Who is viewing, for the shell's `user` capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePageViewer {
    pub id: UserId,
    pub name: String,
    pub email: Option<String>,
    pub owner: bool,
}

/// What a page declares and what its viewer decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePagePermissions {
    pub capabilities: Option<Capabilities>,
    pub contract_version: Option<String>,
    pub revision: Option<DocumentRevisionId>,
    pub writer: bool,
    pub viewer: LivePageViewer,
    pub states: BTreeMap<String, ConsentState>,
    pub servers: Vec<ServerName>,
}

/// `GET .../manifest`: whether a document is a live page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePageManifestView {
    pub declared: bool,
    pub capabilities: Option<Capabilities>,
    pub contract: Option<String>,
    pub servers: Vec<ServerName>,
}

/// `POST .../mcp/call`: one tool call a page asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallRequest {
    pub server: McpServerId,
    pub tool: McpToolName,
    // JSON: MCP tool arguments, schema-less.
    #[serde(default)]
    pub input: Option<Value>,
    #[serde(default)]
    pub approval: Option<String>,
    #[serde(default)]
    pub cache: Option<CacheOption>,
}

/// `POST .../mcp/approve`: the viewer's Allow for one write, as it will be
/// called.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveRequest {
    pub server: McpServerId,
    pub tool: McpToolName,
    // JSON: MCP tool arguments, schema-less.
    #[serde(default)]
    pub input: Option<Value>,
}

/// The one-shot approval a write's call presents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalGrant {
    pub approval: String,
    pub expires_at: DateTime<Utc>,
}

/// `POST .../artifact/publish`: a page writes itself as a new version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishRequest {
    pub html: String,
    pub base_revision: DocumentRevisionId,
}

/// The version a publish landed as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Published {
    pub version: DocumentRevisionId,
}
