//! The address a Remote role reaches the instance's own MCP servers at.
//!
//! A role the instance launched signs in to the instance's internal URL, and
//! its sandbox lets it reach that host alone. Its manifest names every MCP
//! server the instance proxies (under `ApiPaths::MCP_SERVER_PREFIX` on the
//! external URL) at the internal URL instead, so the role reaches them through
//! the address it signs in to and its client attaches the owner's token, which
//! it sends only to the instance's own origin. A caller is a role only by the
//! signed `purpose` claim the instance stamped on its token. Any other server,
//! a third party's included, keeps the address it was declared with, and every
//! other caller's manifest is unchanged.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ValidatedUrl;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::manifest::ManagedMcpServer;
use systemprompt_models::sessions::is_role_purpose;

#[must_use]
pub fn addressed_for_caller(
    servers: Vec<ManagedMcpServer>,
    purpose: Option<&str>,
    external_url: &str,
    internal_url: &str,
) -> Vec<ManagedMcpServer> {
    if !purpose.is_some_and(is_role_purpose) {
        return servers;
    }
    let external = format!(
        "{}{}",
        external_url.trim_end_matches('/'),
        ApiPaths::MCP_SERVER_PREFIX
    );
    let internal = format!(
        "{}{}",
        internal_url.trim_end_matches('/'),
        ApiPaths::MCP_SERVER_PREFIX
    );
    if external == internal {
        return servers;
    }
    servers
        .into_iter()
        .map(|server| readdressed(server, &external, &internal))
        .collect()
}

fn readdressed(mut server: ManagedMcpServer, external: &str, internal: &str) -> ManagedMcpServer {
    let Some(rest) = server.url.as_str().strip_prefix(external) else {
        return server;
    };
    match ValidatedUrl::try_new(format!("{internal}{rest}")) {
        Ok(url) => server.url = url,
        Err(error) => {
            tracing::warn!(server = %server.id, %error, "an instance MCP server keeps its external address for a Remote role: the internal address is not a valid URL");
        },
    }
    server
}
