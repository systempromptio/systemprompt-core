//! The link key and the index configuration the knowledge seams are built over.
//!
//! The link key is derived for `knowledge-http` from the deployment's
//! `encryption_master_key` under its own label, the way the gateway derives
//! its journal key, so no link key is stored and none is shared with another
//! member; links point at the API's external URL. A host that does not hold
//! the master key signs no link and serves no signed route. The index
//! configuration is read from the services root ([`KnowledgeIndexConfig`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::prelude::*;
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::Config;
use systemprompt_manifest::services::root::ActiveServicesRoot;
use systemprompt_security::at_rest::MasterKey;
use systemprompt_traits::SecretStore;

use crate::ai::KnowledgeIndexConfig;
use crate::extension::KNOWLEDGE_HTTP_EXTENSION;
use crate::mcp::links::KnowledgeLinks;

pub const LINK_KEY_LABEL: &[u8] = b"systemprompt.knowledge-links.v1";

pub(super) fn link_signer(r: &Resolved<'_>) -> Option<KnowledgeLinks> {
    let store = r.optional::<Arc<dyn SecretStore>>()?;
    let master = match MasterKey::from_store(&*store) {
        Ok(master) => master,
        Err(error) => {
            tracing::warn!(%error, "the encryption master key is not held here; knowledge links are not signed");
            return None;
        },
    };
    let config = r.optional::<Arc<Config>>()?;
    links_under(&master, &config.api_external_url)
}

#[must_use]
pub fn links_under(master: &MasterKey, api_external_url: &str) -> Option<KnowledgeLinks> {
    let key = master
        .derive(LINK_KEY_LABEL, &ExtensionId::new(KNOWLEDGE_HTTP_EXTENSION))
        .map_err(|error| tracing::warn!(%error, "the knowledge link key could not be derived"))
        .ok()?;
    KnowledgeLinks::new(&key, api_external_url)
        .map_err(|error| tracing::warn!(%error, "the knowledge link key was refused"))
        .ok()
}

pub(super) fn index_config(r: &Resolved<'_>) -> Result<KnowledgeIndexConfig, ProvideError> {
    let Some(root) = r.optional::<ActiveServicesRoot>() else {
        return Ok(KnowledgeIndexConfig::default());
    };
    KnowledgeIndexConfig::load(&root.path).map_err(|error| ProvideError::Failed(Box::new(error)))
}
