//! [`AgentRunnerService`]: the runner service that executes every declared
//! run origin.
//!
//! Every admitted member declares its run origins through
//! [`RunOriginSlot`](crate::contract::RunOriginSlot); `agent_runs` itself
//! declares `a2a` ([`a2a_origin`]), the origin the A2A server queues a run
//! under for an agent whose manifest carries `metadata.agent_run`. This
//! service runs one [`ClaimLoop`] per declared origin, with that origin's
//! concurrency, on every `all` and `runner` node, and hands each claimed run
//! to that origin's [`AgentRunHandler`]. Every handler shares one
//! [`RunCredentialService`]: core issues and revokes every run credential, a
//! member only reacts before and after through its
//! [`RunHooks`](crate::contract::RunHooks).
//!
//! [`AgentRunnerConfig`] holds what the handler needs from the host: the
//! gateway base URL and hook endpoints (both from `Config::api_internal_url`),
//! the JWT issuer for hook tokens, and the root that run directories live
//! under (`<storage data>/agent-runs/<run id>`). [`credential_request`] is the
//! claimed row and request mapped to the run's credentials, named and
//! purposed by the origin's declaration.
//!
//! The service is assembled by its factory ([`AgentRunnerService::new`]) from
//! the full resolver, the one place the sealed runtime `Config` and signing
//! keys are readable: the keys go into the [`RunCredentialService`] that issues
//! one run's credentials and nothing else, so neither the runner-service
//! context nor any hook carries them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod handler;
pub mod hooks;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_config::paths::AppPaths;
use systemprompt_database::DbPool;
use systemprompt_extension::revision_bundles::DynRevisionBundleSource;
use systemprompt_identifiers::{AgentRunId, UserId};
use systemprompt_manifest::Config;
use systemprompt_oauth::repository::OAuthRepositories;
use systemprompt_provider_contracts::JobContext;
use systemprompt_security::DeploymentTokenAuthority;
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::{OwnedTask, RunnerService};
use systemprompt_users::ApiKeyLifetime;
use tokio_util::sync::CancellationToken;

pub use handler::AgentRunHandler;
pub use hooks::HookFailure;
pub use systemprompt_agent::services::a2a_server::AGENT_RUN_ORIGIN_KIND;

use crate::contract::{OriginRuntime, RunOriginDecl};
use crate::credentials::{IssueRunCredentials, RunCredentialLimits, RunCredentialService};
use crate::governance::HookBases;
use crate::layout::RunLayout;
use crate::repository::{AgentRunRepositories, AgentRunRepository};
use crate::request::RunRequest;
use crate::service::{ClaimLoop, RunHandler, claimer_id};

pub const A2A_RUNNER_MAX_CONCURRENT: usize = 2;
pub const A2A_CREDENTIAL_NAME: &str = "a2a-run";
pub const RUNS_DIR: &str = "agent-runs";
pub const CREDENTIAL_GRACE: Duration = Duration::from_secs(300);
const SERVICE_NAME: &str = "agent_runs";
const GOVERN_PATH: &str = "/api/public/hooks/govern";
const TRACK_PATH: &str = "/api/public/hooks/track";

/// The `a2a` origin as `agent_runs` declares it: two runs at a time, keys
/// named `a2a-run-<run id>`, no purpose.
#[must_use]
pub fn a2a_origin() -> RunOriginDecl {
    RunOriginDecl::new(AGENT_RUN_ORIGIN_KIND)
        .max_concurrent(A2A_RUNNER_MAX_CONCURRENT)
        .credential_name(A2A_CREDENTIAL_NAME)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRunnerConfig {
    pub gateway_base_url: String,
    pub hooks: HookBases,
    pub issuer: String,
    pub runs_root: PathBuf,
}

impl AgentRunnerConfig {
    #[must_use]
    pub fn new(api_internal_url: &str, issuer: &str, data_root: &Path) -> Self {
        let base = api_internal_url.trim_end_matches('/');
        Self {
            gateway_base_url: base.to_owned(),
            hooks: HookBases {
                govern_url: format!("{base}{GOVERN_PATH}"),
                track_url: format!("{base}{TRACK_PATH}"),
            },
            issuer: issuer.to_owned(),
            runs_root: Self::runs_root(data_root),
        }
    }

    #[must_use]
    pub fn runs_root(data_root: &Path) -> PathBuf {
        data_root.join(RUNS_DIR)
    }

    #[must_use]
    pub fn layout(&self, run_id: &AgentRunId) -> RunLayout {
        RunLayout::new(self.runs_root.join(run_id.as_str()))
    }
}

#[must_use]
pub fn credential_request(
    origin: &RunOriginDecl,
    user_id: &UserId,
    run_id: &AgentRunId,
    request: &RunRequest,
) -> IssueRunCredentials {
    IssueRunCredentials {
        user_id: user_id.clone(),
        name: origin.credential_name_for(run_id),
        ttl: request.wall_clock + CREDENTIAL_GRACE,
        scopes: request.traffic_binding().into_iter().collect(),
        plugin_id: request.plugin_id.clone(),
        limits: RunCredentialLimits {
            max_budget_usd: request.max_budget_usd,
            max_requests: None,
        },
        purpose: origin.purpose_for(run_id),
    }
}

/// The signing authority a runner mints run credentials with, and the
/// revision source it installs harnesses from when one is provided.
#[derive(Clone)]
pub struct AgentRunnerSources {
    pub signing_keys: SigningKeys,
    pub harness: Option<DynRevisionBundleSource>,
}

impl std::fmt::Debug for AgentRunnerSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRunnerSources")
            .field("harness", &self.harness.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct AgentRunnerService {
    handlers: Vec<Arc<AgentRunHandler>>,
    runs: AgentRunRepository,
    claimed_by: String,
}

impl std::fmt::Debug for AgentRunnerService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRunnerService")
            .field("claimed_by", &self.claimed_by)
            .field("origins", &self.origins())
            .finish_non_exhaustive()
    }
}

impl AgentRunnerService {
    #[must_use]
    pub fn new(
        db: &DbPool,
        oauth: &OAuthRepositories,
        config: &Arc<Config>,
        paths: &AppPaths,
        sources: AgentRunnerSources,
        origins: Vec<OriginRuntime>,
    ) -> Self {
        let AgentRunnerSources {
            signing_keys,
            harness,
        } = sources;
        let runner = AgentRunnerConfig::new(
            &config.api_internal_url,
            &config.jwt_issuer,
            paths.storage().data(),
        );
        let repos = AgentRunRepositories::new(db, oauth.oauth.clone());
        let base = AgentRunHandler::new(
            RunCredentialService::new(
                repos.credentials,
                ApiKeyLifetime::from_max_days(config.api_key_max_lifetime_days),
                Arc::new(DeploymentTokenAuthority::new(
                    signing_keys,
                    config.jwt_issuer.clone(),
                )),
                config,
            ),
            runner,
        );
        let base = match harness {
            Some(source) => base.with_harness_source(source),
            None => base,
        };
        Self::from_handler(
            &base,
            origins,
            repos.runs,
            claimer_id(config.instance_id.as_str()),
        )
    }

    /// One handler per origin, each a clone of `base` (so all share its
    /// credential service, configuration and host) bound to that origin.
    #[must_use]
    pub fn from_handler(
        base: &AgentRunHandler,
        origins: Vec<OriginRuntime>,
        runs: AgentRunRepository,
        claimed_by: String,
    ) -> Self {
        let handlers = origins
            .into_iter()
            .map(|origin| Arc::new(base.clone().for_origin(origin)))
            .collect();
        Self {
            handlers,
            runs,
            claimed_by,
        }
    }

    #[must_use]
    pub fn origins(&self) -> Vec<(&str, usize)> {
        self.handlers
            .iter()
            .map(|handler| {
                let decl = handler.origin();
                (decl.name.as_str(), decl.max_concurrent)
            })
            .collect()
    }

    #[must_use]
    pub fn claim_loops(&self) -> Vec<(ClaimLoop, Arc<dyn RunHandler>)> {
        self.handlers
            .iter()
            .map(|handler| {
                let decl = handler.origin();
                let mut claim =
                    ClaimLoop::new(self.runs.clone(), &decl.name, self.claimed_by.clone());
                claim.max_concurrent = decl.max_concurrent;
                let handler: Arc<dyn RunHandler> = Arc::<AgentRunHandler>::clone(handler);
                (claim, handler)
            })
            .collect()
    }
}

#[async_trait]
impl RunnerService for AgentRunnerService {
    fn name(&self) -> &'static str {
        SERVICE_NAME
    }

    async fn run(&self, _ctx: JobContext, shutdown: CancellationToken) {
        let loops: Vec<OwnedTask<()>> = self
            .claim_loops()
            .into_iter()
            .map(|(claim, handler)| {
                let shutdown = shutdown.clone();
                OwnedTask::spawn("agent_run_claim_loop", async move {
                    claim.run(shutdown, handler).await;
                })
            })
            .collect();
        for task in loops {
            if let Err(error) = task.join_named().await {
                tracing::error!(%error, "agent run claim loop ended abnormally");
            }
        }
    }
}
