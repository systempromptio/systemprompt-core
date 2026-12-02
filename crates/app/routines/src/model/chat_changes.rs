//! The changes a chat asks of an existing routine, as the routines chat tools
//! send them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::nullable::Nullable;
use super::{
    ChatCloudConnector, ChatEvent, ChatNotify, ChatPermissions, ChatRepeat, ChatRetry, ChatSecret,
    JsNumber,
};

/// The changes a chat asks of an existing routine; `''` takes a field away.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatChanges {
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub repeat: Nullable<ChatRepeat>,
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
