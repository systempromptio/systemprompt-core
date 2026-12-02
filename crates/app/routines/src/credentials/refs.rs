//! The credentials a routine's definition names, read from its backend options.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::CredentialName;
use crate::model::{RoutineCredentialKind, RoutineDefinition};

/// One MCP server of the `servers` option: with an `url` the credential is a
/// token, without one an address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerOption {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub credential: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
}

/// What a routine uses a credential for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialUse {
    Repository,
    McpServer { server: String },
    Variable { variable: String },
}

/// A credential a routine names, by name and the kinds that may fill it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialRef {
    pub name: CredentialName,
    pub kinds: Vec<RoutineCredentialKind>,
    pub usage: CredentialUse,
}

fn named(text: &str) -> Option<CredentialName> {
    CredentialName::try_new(text).ok()
}

pub fn credential_refs(definition: &RoutineDefinition) -> Vec<CredentialRef> {
    let mut found = Vec::new();
    if let Some(name) = definition.option_str("access").and_then(named) {
        found.push(CredentialRef {
            name,
            kinds: vec![RoutineCredentialKind::GitToken],
            usage: CredentialUse::Repository,
        });
    }
    let servers: Vec<ServerOption> = definition
        .options
        .get("servers")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default();
    for server in servers {
        let kind = if server.url.is_some() {
            RoutineCredentialKind::McpToken
        } else {
            RoutineCredentialKind::McpUrl
        };
        if let Some(name) = named(&server.credential) {
            found.push(CredentialRef {
                name,
                kinds: vec![kind],
                usage: CredentialUse::McpServer {
                    server: server.name,
                },
            });
        }
    }
    let variables: BTreeMap<String, String> = definition
        .options
        .get("envCredentials")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default();
    for (variable, credential) in variables {
        if let Some(name) = named(&credential) {
            let kinds = vec![
                RoutineCredentialKind::Generic,
                RoutineCredentialKind::GitToken,
            ];
            found.push(CredentialRef {
                name,
                kinds,
                usage: CredentialUse::Variable { variable },
            });
        }
    }
    found
}
