//! [`RemoteRuntimeExtension`] (`remote_runtime`): the composition's
//! [`DynRoleLauncher`], this binary's own headless role in the Linux sandbox.
//!
//! The agent-runs member holds no sandbox; this member, at the composition
//! root that may name both, provides the launcher its `Remote` handler reads.
//! It issues the role's token with the run-credential issuer, which needs the
//! signing keys and the OAuth repositories; a node without them, such as a
//! profile that disables `oauth`, withholds the launcher
//! (`ProvideError::Withheld`) and refuses `Remote` starts, as does a
//! profile that disables `agent_runs`, which then has no `Remote` runtime to
//! launch for. When the
//! launcher is provided, a start-up task sweeps what roles this node was
//! running when it last stopped still hold (`sweep_abandoned`), counting only
//! data roots last changed before the launcher was composed, and kills and
//! removes each abandoned session's cgroup leaf under the delegated parent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::sync::Arc;

use systemprompt_agent_runs::SessionService;
use systemprompt_agent_runs::credentials::RunCredentialService;
use systemprompt_agent_runs::remote::{DynRoleLauncher, RemoteRuntimeConfig, sweep_abandoned};
use systemprompt_agent_runs::repository::AgentRunRepositories;
use systemprompt_database::DbPool;
use systemprompt_engine::environment::sandbox;
use systemprompt_extension::prelude::*;
use systemprompt_manifest::Config;
use systemprompt_oauth::repository::OAuthRepositories;
use systemprompt_security::DeploymentTokenAuthority;
use systemprompt_security::keys::SigningKeys;
use systemprompt_users::ApiKeyLifetime;

use super::headless::HEADLESS;
use super::launcher::HeadlessRoleLauncher;

const SWEEP_TASK: &str = "remote_role_sweep";

#[derive(Debug, Clone, Copy, Default)]
pub struct RemoteRuntimeExtension;

impl Extension for RemoteRuntimeExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "remote_runtime",
            name: "Remote runtime",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.provide(
            |r: &Resolved<'_>| -> Result<DynRoleLauncher, ProvideError> {
                let config = r.get::<Arc<Config>>()?;
                let db = r.get::<DbPool>()?;
                let oauth = r
                    .optional::<Arc<OAuthRepositories>>()
                    .ok_or(ProvideError::Withheld)?;
                let keys = r.get::<SigningKeys>()?;
                let program = std::env::current_exe()
                    .map_err(|error| ProvideError::Failed(Box::new(error)))?;
                let credentials = RunCredentialService::new(
                    AgentRunRepositories::new(&db, oauth.oauth.clone()).credentials,
                    ApiKeyLifetime::from_max_days(config.api_key_max_lifetime_days),
                    Arc::new(DeploymentTokenAuthority::new(
                        keys,
                        config.jwt_issuer.clone(),
                    )),
                    &config,
                );
                let remote = r
                    .optional::<RemoteRuntimeConfig>()
                    .ok_or(ProvideError::Withheld)?;
                let sessions = r
                    .optional::<SessionService>()
                    .ok_or(ProvideError::Withheld)?;
                let sweeper = credentials.clone();
                let booted = std::time::SystemTime::now();
                let cgroup_parent = remote.cgroup_parent.clone();
                let leaf_parent = cgroup_parent.clone();
                r.tasks().spawn(SWEEP_TASK, async move {
                    let leftover = |name: &str| {
                        leaf_parent.as_deref().map_or(Ok(false), |parent| {
                            sandbox::remove_cgroup_leaf(parent, name)
                        })
                    };
                    match sweep_abandoned(&remote, &sessions, &sweeper, booted, leftover).await {
                        Ok(0) => {},
                        Ok(swept) => {
                            tracing::info!(swept, "abandoned remote roles were swept");
                        },
                        Err(error) => {
                            tracing::warn!(%error, "the abandoned remote role sweep failed");
                        },
                    }
                });
                let launcher = HeadlessRoleLauncher::new(
                    program,
                    vec![OsString::from(HEADLESS)],
                    &config.api_internal_url,
                    credentials,
                    cgroup_parent,
                )
                .ok_or_else(|| {
                    ProvideError::Failed(Box::new(std::io::Error::other(
                        "the internal API URL names no host and port",
                    )))
                })?;
                Ok(Arc::new(launcher))
            },
        );
        Ok(())
    }
}
