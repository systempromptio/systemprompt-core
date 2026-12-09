//! The first line of a remote role's standard input: the access token, and
//! after it, when the role was issued one, the hook grant (plugin id, token
//! and expiry in unix seconds), separated by spaces.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent_runs::credentials::RunCredentials;
use systemprompt_identifiers::PluginId;

pub(super) fn first_line(credentials: &RunCredentials, plugin: Option<&PluginId>) -> String {
    let access = credentials.pat.as_str();
    match (
        plugin,
        &credentials.hook_token,
        credentials.hook_token_expires_at,
    ) {
        (Some(plugin), Some(token), Some(expires_at)) => format!(
            "{access} {} {token} {}\n",
            plugin.as_str(),
            expires_at.timestamp()
        ),
        _ => format!("{access}\n"),
    }
}
