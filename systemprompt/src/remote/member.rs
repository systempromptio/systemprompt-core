//! [`RemoteRuntimeExtension`] (`remote_runtime`): the composition's
//! [`DynRoleLauncher`], this binary's own headless role in the Linux sandbox.
//!
//! The agent-runs member holds no sandbox; this member, at the composition
//! root that may name both, provides the launcher its `Remote` handler reads.
//! It issues the role's token with the run-credential issuer, which needs the
//! signing keys and the OAuth repositories; a node without them, such as a
//! profile that disables `oauth`, withholds the launcher
//! (`ProvideError::Withheld`) and refuses `Remote` starts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::sync::Arc;

use systemprompt_agent_runs::credentials::RunCredentialService;
use systemprompt_agent_runs::remote::DynRoleLauncher;
use systemprompt_agent_runs::repository::AgentRunRepositories;
use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_manifest::Config;
use systemprompt_oauth::repository::OAuthRepositories;
use systemprompt_security::DeploymentTokenAuthority;
use systemprompt_security::keys::SigningKeys;
use systemprompt_users::ApiKeyLifetime;

use super::headless::HEADLESS;
use super::launcher::HeadlessRoleLauncher;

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
                let launcher = HeadlessRoleLauncher::new(
                    program,
                    vec![OsString::from(HEADLESS)],
                    &config.api_internal_url,
                    credentials,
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
