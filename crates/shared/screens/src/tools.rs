//! The question a tool puts to the permission layer, as a view shows it
//! waiting for an answer. The tool contract itself stays in
//! `systemprompt_engine::tools`, which re-exports this at its old path.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One question to the permission layer.
///
/// `permission` names it (`shell`, `edit`, `read`,
/// `external_directory`, …); every pattern in `patterns` must be allowed;
/// `always` holds the patterns remembered when the user approves "always",
/// where a trailing ` *` means "with any arguments".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PermissionRequest {
    pub permission: String,
    pub patterns: Vec<String>,
    pub always: Vec<String>,
    pub title: String,
    // JSON: details shown with the question; their shape depends on the permission.
    pub metadata: Value,
}
