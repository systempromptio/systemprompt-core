//! The first line a remote role reads on standard input: its access token
//! alone, or followed by the hook grant its instance minted for the session
//! (`<plugin id> <hook token> <expiry in unix seconds>`, separated by spaces).
//! With that grant the role reports its tool calls to the governance hooks
//! without provisioning a hook client, which a role's credential may not do.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_device::client::HookGrant;
use systemprompt_device::protocol::HookToken;
use systemprompt_device::secure::Zeroizing;
use systemprompt_identifiers::PluginId;

#[derive(Debug, Clone)]
pub(crate) struct RoleHook {
    pub(crate) plugin: PluginId,
    pub(crate) grant: HookGrant,
}

pub(crate) fn split(line: &Zeroizing<String>) -> (Zeroizing<String>, Option<RoleHook>) {
    let mut fields = line.split_whitespace();
    let access = Zeroizing::new(fields.next().unwrap_or_default().to_owned());
    let hook = match (fields.next(), fields.next(), fields.next()) {
        (Some(plugin), Some(token), Some(expires)) => grant(plugin, token, expires),
        _ => None,
    };
    (access, hook)
}

fn grant(plugin: &str, token: &str, expires: &str) -> Option<RoleHook> {
    let expires_at = expires
        .parse::<i64>()
        .ok()
        .and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0))?;
    let token = HookToken::new(token).ok()?;
    let expires_in = (expires_at - Utc::now()).to_std().unwrap_or_default();
    Some(RoleHook {
        plugin: PluginId::new(plugin),
        grant: HookGrant {
            token,
            expires_in,
            expires_at,
        },
    })
}
