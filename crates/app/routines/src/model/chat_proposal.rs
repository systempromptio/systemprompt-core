//! A routine a chat proposes or changes, as the routines chat tools send it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::JsNumber;
use super::nullable::Nullable;

/// How often a proposed routine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRepeat {
    Manual,
    Daily,
    Weekdays,
    Weekly,
    Monthly,
    Cron,
}

/// Where a proposed routine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatWhere {
    Local,
    Farm,
}

/// Whether a proposed routine asks before tools run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatPermissions {
    Ask,
    Bypass,
}

/// When the user is told about a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatNotify {
    Failures,
    Every,
    Never,
}

/// The MCP event a proposed routine runs on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatEvent {
    pub server: String,
    pub event: String,
    // JSON: the subscription arguments are the MCP server's own, with no schema to derive from.
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub args: Nullable<BTreeMap<String, serde_json::Value>>,
}

/// The retry policy a chat proposes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRetry {
    pub attempts: JsNumber,
    pub minutes: JsNumber,
}

/// An MCP server a Cloud routine reaches through one of the user's credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCloudConnector {
    pub credential: String,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub url: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Nullable<String>,
}

/// A credential a Cloud routine gets as an environment variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSecret {
    pub variable: String,
    pub credential: String,
}

/// A routine a chat proposes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatProposal {
    pub name: String,
    pub repeat: ChatRepeat,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub instructions: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub time: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub days: Nullable<Vec<JsNumber>>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub day: Nullable<JsNumber>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub cron: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub timezone: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub once: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub event: Nullable<ChatEvent>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub command: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub check: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub retry: Nullable<ChatRetry>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub r#where: Nullable<ChatWhere>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub permissions: Nullable<ChatPermissions>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub folder: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub connectors: Nullable<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub repository: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub branch: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub repository_credential: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub cloud_connectors: Nullable<Vec<ChatCloudConnector>>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub secrets: Nullable<Vec<ChatSecret>>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub notify: Nullable<ChatNotify>,
}
