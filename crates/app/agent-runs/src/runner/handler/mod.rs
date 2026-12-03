//! [`AgentRunHandler`]: one claimed run of one declared origin, from claim to
//! finish.
//!
//! Per run, in order: decode the stored [`RunRequest`], prepare the run
//! directory, call the origin's `before_run` hook, issue the run's
//! credentials to the row's user (named and purposed by the origin's
//! declaration), write the governance hooks file when the request names a
//! plugin, execute the host, revoke the credentials whatever happens, finish
//! the row with its outcome and, once the row is finished, call the origin's
//! `after_run` hook with the finished row.
//!
//! A `before_run` error, panic or timeout, or a workspace it returns outside
//! the run directory, finishes the row `failed` / `host_crashed` with no
//! credential issued. An `after_run` failure is logged and never changes the
//! row. Neither hook sees the credentials, the runtime configuration, the
//! signing keys or the lease. A failure before the outcome is recorded still
//! finishes the row (`failed`, `host_crashed`), so no run and no task is left
//! in flight.
//!
//! Every write carries the claim's lease; once one reports the lease lost
//! the handler stops and writes nothing more to the run.
//!
//! A `tasks/cancel` from A2A records `cancel_requested_at`; the claim loop
//! cancels a run only on shutdown or a lost lease, so the handler polls that
//! column and cancels the run token. A run stopped by shutdown with no
//! cancel requested is released back to `queued` for the next claimer to
//! resume instead of finishing as `cancelled`, and `after_run` is not called
//! for it. [`AgentRunHandler::with_host`] pins the host adapter instead of
//! resolving it from the request.
//!
//! A request naming a harness loads that revision for the row's user through
//! the injected `DynRevisionBundleSource`; a missing source or a failed load
//! finishes the row as `harness_unavailable` without spawning, and a loaded
//! harness records its digest on the row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod finish;
mod prepare;

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::revision_bundles::DynRevisionBundleSource;

use super::{AgentRunnerConfig, a2a_origin};
use crate::contract::{OriginRuntime, RunOriginDecl};
use crate::credentials::RunCredentialService;
use crate::error::{AgentRunsError, AgentRunsResult};
use crate::host::HeadlessHost;
use crate::outcome::{ErrorClass, RunOutcome, RunStatus};
use crate::service::{ClaimedRun, RunHandler};

#[derive(Clone)]
pub struct AgentRunHandler {
    credentials: Arc<RunCredentialService>,
    config: Arc<AgentRunnerConfig>,
    origin: Arc<OriginRuntime>,
    host: Option<Arc<dyn HeadlessHost>>,
    harness: Option<DynRevisionBundleSource>,
}

impl std::fmt::Debug for AgentRunHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRunHandler")
            .field("config", &self.config)
            .field("origin", &self.origin)
            .field("host_pinned", &self.host.is_some())
            .finish_non_exhaustive()
    }
}

impl AgentRunHandler {
    #[must_use]
    pub fn new(credentials: RunCredentialService, config: AgentRunnerConfig) -> Self {
        Self {
            credentials: Arc::new(credentials),
            config: Arc::new(config),
            origin: Arc::new(OriginRuntime::new(a2a_origin())),
            host: None,
            harness: None,
        }
    }

    #[must_use]
    pub fn for_origin(mut self, origin: OriginRuntime) -> Self {
        self.origin = Arc::new(origin);
        self
    }

    #[must_use]
    pub fn origin(&self) -> &RunOriginDecl {
        &self.origin.decl
    }

    #[must_use]
    pub fn with_host(mut self, host: Arc<dyn HeadlessHost>) -> Self {
        self.host = Some(host);
        self
    }

    #[must_use]
    pub fn with_harness_source(mut self, source: DynRevisionBundleSource) -> Self {
        self.harness = Some(source);
        self
    }
}

#[async_trait]
impl RunHandler for AgentRunHandler {
    async fn run(&self, claimed: ClaimedRun) -> AgentRunsResult<()> {
        let layout = self.config.layout(&claimed.row.id);
        let mut workspace = None;
        match self.drive(&claimed, &layout, &mut workspace).await {
            Ok(()) => {},
            Err(error @ AgentRunsError::LeaseLost { .. }) => return Err(error),
            Err(error) => self.finish_failed(&claimed, &error).await?,
        }
        self.after(&claimed, layout, workspace).await;
        Ok(())
    }
}

fn unexecuted(status: RunStatus, error_class: ErrorClass, error: &str) -> RunOutcome {
    RunOutcome {
        status,
        error_class,
        session_id: None,
        cost_microdollars: 0,
        input_tokens: 0,
        output_tokens: 0,
        turns: 0,
        duration_ms: 0,
        structured_output: None,
        exit_code: None,
        error: Some(error.to_owned()),
        final_text: None,
    }
}
