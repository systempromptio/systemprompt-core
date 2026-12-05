//! External-agent ("super-agent") catalog config.
//!
//! External agents are native apps and CLI tools that run **off** our
//! infrastructure (Claude Desktop, Codex CLI, Claude Code) and connect to the
//! gateway via the systemprompt-bridge binary
//! (`systemprompt-core/bin/bridge`). They are intentionally distinct from
//! [`AgentConfig`](super::AgentConfig), which describes server-side A2A agents
//! we run.
//!
//! The bridge owns its own static `HostApp` registry; this gateway-side YAML
//! is the catalog the admin UI lists, the operator's `enabled` flag, and
//! `default_enabled: false` for a host each user must turn on.
//! The `id` field MUST equal the bridge's `HostApp::id()` for the same host
//! (e.g. `claude_desktop`, `codex_cli`).
//!
//! An entry keyed by a host the bridge configures names that host. An entry
//! keyed by any other host id declares a host that configures itself: it
//! carries `host_owned` (its product, the first bridge release able to
//! parse its id and the skill layout its installed skills take, `claude`
//! unless it names another), and the host is served only while the entry says
//! `enabled: true`. A bridge-configured host is served unless its entry says
//! `enabled: false`.
//!
//! `extensions` names the optional feature extensions a host compiled with
//! them may turn on; the signed manifest carries the list as
//! `host_extensions` for each host the user has enabled. An extension adds
//! capability and nothing else: a host that is not told of one runs without
//! it, so nothing that restricts or enforces may be an extension. Only an
//! entry that declares a host that configures itself may declare any, and
//! each id is a kebab-case [`ExtensionId`] slug refused at load when malformed.
//!
//! [`validate_catalog`] refuses an entry whose key is not a host id, and an
//! entry that names no bridge-configured host and carries no `host_owned`
//! declaration: such an entry would be read by nothing, so an
//! `enabled: false` under a mistyped key would leave its host served. It
//! refuses `host_owned` on a bridge-configured host, a `host_owned` key that
//! is a reserved word (a non-host client kind such as `internal` or `other`,
//! an execution source, or `cowork`), which would let the host's requests be
//! recorded as something other than a host, an entry whose key differs from
//! its `id`, and
//! two entries whose keys name one host (`codex_cli` beside `codex-cli`):
//! which of the two would supply `enabled` and the signed extension list is
//! otherwise an accident of map order.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{ExtensionId, ExternalAgentId, HostId, HostProductId};
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostDescriptor, HostKind, SkillLayout,
};
use systemprompt_models::errors::{ServicesValidationError, ValidationSubject};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExternalAgentKind {
    DesktopApp,
    CliTool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalAgentConfig {
    pub id: ExternalAgentId,
    pub display_name: String,
    pub kind: ExternalAgentKind,
    pub enabled: bool,
    #[serde(default = "default_enabled")]
    pub default_enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub docs_url: Option<String>,
    #[serde(default)]
    pub desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "systemprompt_identifiers::extension::slug::deserialize_vec"
    )]
    pub extensions: Vec<ExtensionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_owned: Option<HostOwnedDeclaration>,
}

/// The declaration of a host that configures itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostOwnedDeclaration {
    pub product: HostProductId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_bridge_version: Option<semver::Version>,
    #[serde(default)]
    pub skill_layout: SkillLayout,
}

#[must_use]
pub fn external_agent_host(key: &ExternalAgentId) -> Option<HostId> {
    HostId::try_new(key.as_str().replace('_', "-")).ok()
}

fn named_host(
    key: &ExternalAgentId,
    agent: &ExternalAgentConfig,
) -> Result<HostId, ServicesValidationError> {
    let subject = || ValidationSubject::named("External agent", key.as_str());
    let Some(host) = external_agent_host(key) else {
        return Err(ServicesValidationError::invalid_field(
            subject(),
            format!("key '{}' is not a host id", key.as_str()),
        ));
    };
    match (HostKind::from_id(&host), &agent.host_owned) {
        (None, Some(_)) if HostCatalog::is_reserved(&host) => {
            Err(ServicesValidationError::invalid_field(
                subject(),
                format!("'{host}' is a reserved word and cannot name a host_owned host"),
            ))
        },
        (Some(_), None) | (None, Some(_)) => Ok(host),
        (Some(_), Some(_)) => Err(ServicesValidationError::invalid_field(
            subject(),
            format!(
                "'{}' names a host the bridge configures and cannot be declared host_owned",
                key.as_str()
            ),
        )),
        (None, None) => {
            let known: Vec<String> = HostKind::ALL
                .iter()
                .map(|host| host.as_str().replace('-', "_"))
                .collect();
            Err(ServicesValidationError::invalid_field(
                subject(),
                format!(
                    "key '{}' names no host; expected one of {} or a host_owned declaration",
                    key.as_str(),
                    known.join(", ")
                ),
            ))
        },
    }
}

impl ExternalAgentConfig {
    #[must_use]
    pub fn host_descriptor(&self, host: &HostId) -> Option<HostDescriptor> {
        let declared = self.host_owned.as_ref()?;
        Some(HostDescriptor {
            id: host.clone(),
            product: declared.product.clone(),
            app_kind: match self.kind {
                ExternalAgentKind::DesktopApp => HostAppKind::DesktopApp,
                ExternalAgentKind::CliTool => HostAppKind::CliTool,
            },
            config_owner: ConfigOwner::Host,
            min_bridge_version: declared.min_bridge_version.clone(),
            hook_family: HookFamily::HostOwned,
            skill_layout: declared.skill_layout,
        })
    }

    pub fn validate(&self, key: &ExternalAgentId) -> Result<(), ServicesValidationError> {
        let subject = || ValidationSubject::named("External agent", key.as_str());
        named_host(key, self)?;
        if self.id.as_str() != key.as_str() {
            return Err(ServicesValidationError::invalid_field(
                subject(),
                format!(
                    "id '{}' differs from its key '{}'",
                    self.id.as_str(),
                    key.as_str()
                ),
            ));
        }
        if self.extensions.is_empty() {
            return Ok(());
        }
        if self.host_owned.is_none() {
            return Err(ServicesValidationError::invalid_field(
                subject(),
                format!(
                    "extensions are declared but '{}' names a host the bridge configures",
                    key.as_str()
                ),
            ));
        }
        let mut seen = BTreeSet::new();
        for extension in &self.extensions {
            if !seen.insert(extension.as_str()) {
                return Err(ServicesValidationError::invalid_field(
                    subject(),
                    format!("extension '{extension}' is listed twice"),
                ));
            }
        }
        Ok(())
    }
}

pub fn validate_catalog<S: std::hash::BuildHasher>(
    agents: &HashMap<ExternalAgentId, ExternalAgentConfig, S>,
) -> Result<(), ServicesValidationError> {
    let mut keys: Vec<&ExternalAgentId> = agents.keys().collect();
    keys.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut by_host: BTreeMap<HostId, &ExternalAgentId> = BTreeMap::new();
    for key in keys {
        let Some(agent) = agents.get(key) else {
            continue;
        };
        agent.validate(key)?;
        let host = named_host(key, agent)?;
        if let Some(other) = by_host.insert(host.clone(), key) {
            return Err(ServicesValidationError::invalid_field(
                ValidationSubject::named("External agent", key.as_str()),
                format!(
                    "'{}' and '{}' both name the host '{host}'; keep one entry",
                    other.as_str(),
                    key.as_str()
                ),
            ));
        }
    }
    Ok(())
}

const fn default_enabled() -> bool {
    true
}
