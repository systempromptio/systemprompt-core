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

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_traits::OwnedTask;

use super::{AgentRunnerConfig, a2a_origin, credential_request, hooks};
use crate::contract::{AfterRun, BeforeRun, OriginRuntime, RunOriginDecl};
use crate::credentials::{RunCredentialService, RunCredentials};
use crate::error::{AgentRunsError, AgentRunsResult};
use systemprompt_extension::revision_bundles::DynRevisionBundleSource;

use crate::execute::harness::HarnessError;
use crate::execute::{ExecuteParams, RunReport, error_chain, execute, execute_with_host};
use crate::governance::hooks_file;
use crate::host::HeadlessHost;
use crate::layout::RunLayout;
use crate::outcome::{ErrorClass, RunOutcome, RunStatus};
use crate::repository::{Released, RunStarted};
use crate::request::{HarnessRef, RunRequest};
use crate::service::{ClaimedRun, DbEventSink, RunHandler};
use systemprompt_models::managed::RevisionBundle;

const CANCEL_POLL: Duration = Duration::from_secs(2);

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
    /// A handler for the `a2a` origin with no hooks; [`Self::for_origin`]
    /// rebinds it.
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

    async fn load_harness(
        &self,
        claimed: &ClaimedRun,
        harness: &HarnessRef,
    ) -> Result<RevisionBundle, HarnessError> {
        let Some(source) = &self.harness else {
            return Err(HarnessError::NoSource);
        };
        source
            .revision_bundle(&claimed.row.user_id, &harness.revision_id)
            .await
            .map_err(HarnessError::Load)
    }

    async fn drive(
        &self,
        claimed: &ClaimedRun,
        layout: &RunLayout,
        workspace: &mut Option<PathBuf>,
    ) -> AgentRunsResult<()> {
        let row = &claimed.row;
        let mut request: RunRequest = serde_json::from_value(row.request.clone())?;
        *workspace = Some(request.workspace.clone());
        if claimed.repo.find_cancel_requested(&row.id).await? {
            let outcome = unexecuted(
                RunStatus::Cancelled,
                ErrorClass::Ok,
                "cancelled before start",
            );
            return claimed
                .repo
                .finish(&row.id, &claimed.lease, &outcome, None)
                .await?
                .applied(&row.id);
        }
        layout.create().await?;
        if let Some(run_hooks) = &self.origin.hooks {
            let before = BeforeRun {
                run_id: row.id.clone(),
                origin: self.origin.decl.name.clone(),
                row: row.clone(),
                request: request.clone(),
                layout: layout.clone(),
            };
            match hooks::before_run(run_hooks, before, self.origin.decl.hook_timeout).await {
                Ok(Some(path)) => {
                    request.workspace.clone_from(&path);
                    *workspace = Some(path);
                },
                Ok(None) => {},
                Err(error) => {
                    tracing::warn!(run_id = %row.id, origin = %self.origin.decl.name, %error, "agent run refused by its before_run hook");
                    let outcome = unexecuted(
                        RunStatus::Failed,
                        ErrorClass::HostCrashed,
                        &error.to_string(),
                    );
                    return claimed
                        .repo
                        .finish(&row.id, &claimed.lease, &outcome, None)
                        .await?
                        .applied(&row.id);
                },
            }
        }
        let credentials = self
            .credentials
            .issue(credential_request(
                &self.origin.decl,
                &row.user_id,
                &row.id,
                &request,
            ))
            .await?;
        let result = self.run_host(claimed, &request, layout, &credentials).await;
        if let Err(error) = self.credentials.revoke(&credentials).await {
            tracing::warn!(run_id = %row.id, %error, "agent run credentials not revoked");
        }
        result
    }

    async fn run_host(
        &self,
        claimed: &ClaimedRun,
        request: &RunRequest,
        layout: &RunLayout,
        credentials: &RunCredentials,
    ) -> AgentRunsResult<()> {
        let id = &claimed.row.id;
        let started = RunStarted {
            run_dir: &layout.root,
            pid: None,
            gateway_session_id: Some(&credentials.gateway_session_id),
            api_key_id: Some(&credentials.api_key_id),
        };
        claimed
            .repo
            .update_started(id, &claimed.lease, started)
            .await?
            .applied(id)?;
        let hooks = match (&request.plugin_id, &credentials.hook_token) {
            (Some(plugin_id), Some(token)) => {
                hooks_file(request.host, plugin_id, token, &self.config.hooks, layout).await?
            },
            _ => None,
        };
        let bundle = match &request.harness {
            None => None,
            Some(harness) => match self.load_harness(claimed, harness).await {
                Ok(bundle) => {
                    claimed
                        .repo
                        .record_harness_digest(id, &claimed.lease, &harness.bundle_digest)
                        .await?
                        .applied(id)?;
                    Some(bundle)
                },
                Err(error) => {
                    tracing::warn!(run_id = %id, %error, "harness unavailable");
                    let outcome = unexecuted(
                        RunStatus::Failed,
                        ErrorClass::HarnessUnavailable,
                        &error_chain(&error),
                    );
                    return claimed
                        .repo
                        .finish(id, &claimed.lease, &outcome, None)
                        .await?
                        .applied(id);
                },
            },
        };
        let sink = DbEventSink::new(claimed);
        let existing = claimed.repo.count_events(id).await?;
        let params = ExecuteParams {
            request,
            layout,
            credentials,
            gateway_base_url: &self.config.gateway_base_url,
            hooks_file: hooks,
            seq_after: (existing > 0).then(|| existing - 1),
            sink: &sink,
            cancel: claimed.run_token.clone(),
            harness: request.harness.as_ref().zip(bundle.as_ref()),
        };
        let watcher = watch_cancel(claimed);
        let report = match &self.host {
            Some(host) => execute_with_host(host.as_ref(), params).await,
            None => execute(params).await,
        };
        watcher.abort();
        settle(claimed, &report?).await
    }

    async fn finish_failed(
        &self,
        claimed: &ClaimedRun,
        error: &AgentRunsError,
    ) -> AgentRunsResult<()> {
        let id = &claimed.row.id;
        tracing::error!(run_id = %id, %error, "agent run failed before it finished");
        let outcome = unexecuted(
            RunStatus::Failed,
            ErrorClass::HostCrashed,
            &error.to_string(),
        );
        claimed
            .repo
            .finish(id, &claimed.lease, &outcome, None)
            .await?
            .applied(id)
    }

    async fn after(&self, claimed: &ClaimedRun, layout: RunLayout, workspace: Option<PathBuf>) {
        let Some(run_hooks) = &self.origin.hooks else {
            return;
        };
        let id = &claimed.row.id;
        let row = match claimed.repo.find_run(id).await {
            Ok(Some(row)) if row.status.is_terminal() => row,
            Ok(_) => return,
            Err(error) => {
                tracing::warn!(run_id = %id, %error, "after_run skipped: the finished row is unreadable");
                return;
            },
        };
        let after = AfterRun {
            run_id: id.clone(),
            origin: self.origin.decl.name.clone(),
            row,
            workspace: workspace.unwrap_or_else(|| layout.workspace.clone()),
            layout,
        };
        if let Err(error) = hooks::after_run(run_hooks, after, self.origin.decl.hook_timeout).await
        {
            tracing::warn!(run_id = %id, origin = %self.origin.decl.name, %error, "after_run hook failed; the row is unchanged");
        }
    }
}

async fn settle(claimed: &ClaimedRun, report: &RunReport) -> AgentRunsResult<()> {
    let id = &claimed.row.id;
    if claimed.interrupted()
        && report.outcome.status == RunStatus::Cancelled
        && !claimed.repo.find_cancel_requested(id).await?
    {
        let released = claimed
            .repo
            .release(id, &claimed.lease, claimed.max_releases)
            .await?
            .applied(id)?;
        if released == Released::Exhausted {
            tracing::warn!(run_id = %id, "agent run interrupted by shutdown too often; failed");
        } else {
            tracing::info!(run_id = %id, "agent run interrupted by shutdown; released");
        }
        return Ok(());
    }
    let diff = serde_json::to_value(&report.diff)?;
    claimed
        .repo
        .finish(id, &claimed.lease, &report.outcome, Some(&diff))
        .await?
        .applied(id)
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

fn watch_cancel(claimed: &ClaimedRun) -> OwnedTask<()> {
    let repo = claimed.repo.clone();
    let token = claimed.run_token.clone();
    let id = claimed.row.id.clone();
    OwnedTask::spawn("agent_run_cancel_watch", async move {
        loop {
            tokio::select! {
                () = token.cancelled() => return,
                () = tokio::time::sleep(CANCEL_POLL) => {},
            }
            match repo.find_cancel_requested(&id).await {
                Ok(true) => {
                    token.cancel();
                    return;
                },
                Ok(false) => {},
                Err(error) => tracing::warn!(run_id = %id, %error, "agent run cancel poll failed"),
            }
        }
    })
}
