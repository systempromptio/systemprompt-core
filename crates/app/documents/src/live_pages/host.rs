//! The live-page surface of this host: the operator's policy file and the
//! MCP servers the services configuration declares.
//!
//! The policy is read from `<services>/documents/live-pages.yaml`; a host
//! without the file closes every server to every page. A file that does not
//! parse refuses the build, so a typo never opens or closes a server
//! silently.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_identifiers::McpServerId;
use systemprompt_manifest::services::ServicesConfig;
use systemprompt_models::documents::live_pages::policy::POLICY_FILE;
use systemprompt_models::documents::live_pages::{LivePagesPolicy, LivePagesPolicyError};

use super::{LivePageServer, LivePages};

const POLICY_DIR: &str = "documents";

/// Why the live-page surface could not be built.
#[derive(Debug, thiserror::Error)]
pub enum LivePagesLoadError {
    #[error("the live-pages policy could not be read")]
    Read(#[source] std::io::Error),
    #[error(transparent)]
    Policy(#[from] LivePagesPolicyError),
}

pub fn load_live_pages(
    services_root: &Path,
    services: &ServicesConfig,
) -> Result<LivePages, LivePagesLoadError> {
    let path = services_root.join(POLICY_DIR).join(POLICY_FILE);
    let policy = match std::fs::read_to_string(&path) {
        Ok(text) => LivePagesPolicy::parse(&text)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => LivePagesPolicy::default(),
        Err(error) => return Err(LivePagesLoadError::Read(error)),
    };
    let servers = services.mcp_servers.iter().map(|(name, deployment)| {
        (
            McpServerId::new(name.as_str()),
            LivePageServer {
                enabled: deployment.enabled,
                connector_name: deployment
                    .connector
                    .as_ref()
                    .and_then(|connector| connector.display_name.clone()),
            },
        )
    });
    Ok(LivePages::new(policy, servers))
}
