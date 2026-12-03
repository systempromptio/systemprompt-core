//! The one admission every live-page call passes, in the order the page's
//! runtime documents its codes, and the viewer's standing decisions.
//!
//! The server exists here (`bad_request`) and is on (`server_unavailable`);
//! the manifest declares the pair (`not_in_manifest`); the operator's policy
//! allows it (`blocked_by_policy`); and the viewer allowed the server for
//! this page (`approval_required` until asked, `not_in_manifest` once
//! declined). Nothing passes by default.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::documents::live_pages::{Capabilities, ConsentState, LivePageCode};

use super::{ConsentRecord, LivePageRefusal, LivePages};

const ALL_SERVERS: &str = "mcp";

/// Where a server stands for a live page on this instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerStanding {
    Unknown,
    Off,
    Closed,
    Open,
}

#[must_use]
pub fn mcp_scope(server: &McpServerId) -> String {
    format!("mcp:{server}")
}

#[must_use]
pub fn consent_of(consents: &[ConsentRecord], scope: &str) -> ConsentState {
    match consents.iter().find(|consent| consent.scope == scope) {
        None => ConsentState::Prompt,
        Some(consent) if consent.granted => ConsentState::Granted,
        Some(_) => ConsentState::Denied,
    }
}

pub fn admit(
    live: &LivePages,
    manifest: Option<&Capabilities>,
    consents: &[ConsentRecord],
    server: &McpServerId,
    tool: &McpToolName,
) -> Result<(), LivePageRefusal> {
    let refuse = |code, message| Err(LivePageRefusal::new(code, message));
    let standing = live.standing(server);
    match standing {
        ServerStanding::Unknown => {
            return refuse(
                LivePageCode::BadRequest,
                "this instance has no such MCP server",
            );
        },
        ServerStanding::Off => {
            return refuse(
                LivePageCode::ServerUnavailable,
                "this MCP server is switched off",
            );
        },
        ServerStanding::Closed | ServerStanding::Open => {},
    }
    if !manifest.is_some_and(|manifest| manifest.declares(server, tool)) {
        return refuse(
            LivePageCode::NotInManifest,
            "the page does not declare this tool",
        );
    }
    if standing == ServerStanding::Closed || !live.allows(server, tool) {
        return refuse(
            LivePageCode::BlockedByPolicy,
            "this instance's policy keeps pages off this tool",
        );
    }
    match consent_of(consents, &mcp_scope(server)) {
        ConsentState::Granted => Ok(()),
        ConsentState::Prompt => refuse(
            LivePageCode::ApprovalRequired,
            "the viewer has not allowed this server for the page yet",
        ),
        ConsentState::Denied => refuse(
            LivePageCode::NotInManifest,
            "the viewer turned this server off for the page",
        ),
    }
}

#[must_use]
pub fn scope_states(
    manifest: Option<&Capabilities>,
    consents: &[ConsentRecord],
) -> BTreeMap<String, ConsentState> {
    let Some(manifest) = manifest else {
        return BTreeMap::new();
    };
    let mut states = BTreeMap::new();
    let decided: Vec<ConsentState> = manifest
        .servers()
        .iter()
        .map(|declared| {
            let scope = mcp_scope(&declared.server);
            let consent = consent_of(consents, &scope);
            states.insert(scope, consent);
            consent
        })
        .collect();
    if !decided.is_empty() {
        let all = if decided
            .iter()
            .all(|consent| *consent == ConsentState::Granted)
        {
            ConsentState::Granted
        } else if decided.contains(&ConsentState::Prompt) {
            ConsentState::Prompt
        } else {
            ConsentState::Denied
        };
        states.insert(ALL_SERVERS.to_owned(), all);
    }
    if manifest.publishes() {
        states.insert("artifact".to_owned(), ConsentState::Granted);
    }
    if manifest.user.is_some() {
        states.insert("user".to_owned(), ConsentState::Granted);
    }
    states
}

pub fn servers_in(
    manifest: Option<&Capabilities>,
    scope: &str,
) -> Result<Vec<McpServerId>, LivePageRefusal> {
    let declared = manifest
        .map(|manifest| {
            manifest
                .servers()
                .iter()
                .map(|server| server.server.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let chosen: Vec<McpServerId> = match scope.strip_prefix("mcp:") {
        _ if scope == ALL_SERVERS => declared,
        Some(server) => declared
            .into_iter()
            .filter(|declared| declared.as_str() == server)
            .collect(),
        None => Vec::new(),
    };
    if chosen.is_empty() {
        return Err(LivePageRefusal::new(
            LivePageCode::BadRequest,
            "a viewer decides `mcp` or `mcp:<server>` for a server the page declares",
        ));
    }
    Ok(chosen)
}
