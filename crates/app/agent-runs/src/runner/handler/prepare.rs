//! Driving one claimed run: decode its request, prepare its directory, run
//! `before_run`, issue its credentials and execute the host. The host receives
//! the request with the run's MCP token bound into every HTTP server that asks
//! for it; the stored row is never rewritten with it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::time::Duration;

use systemprompt_models::managed::RevisionBundle;
use systemprompt_traits::OwnedTask;

use super::super::{credential_request, hooks};
use super::finish::settle;
use super::{AgentRunHandler, unexecuted};
use crate::contract::BeforeRun;
use crate::credentials::RunCredentials;
use crate::error::AgentRunsResult;
use crate::execute::harness::HarnessError;
use crate::execute::{ExecuteParams, error_chain, execute, execute_with_host};
use crate::governance::hooks_file;
use crate::layout::RunLayout;
use crate::outcome::{ErrorClass, RunStatus};
use crate::repository::RunStarted;
use crate::request::{HarnessRef, RunRequest};
use crate::service::{ClaimedRun, DbEventSink};

const CANCEL_POLL: Duration = Duration::from_secs(2);

impl AgentRunHandler {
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

    pub(super) async fn drive(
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
                    let outcome =
                        unexecuted(RunStatus::Failed, error.error_class(), &error.to_string());
                    return claimed
                        .repo
                        .finish(&row.id, &claimed.lease, &outcome, None)
                        .await?
                        .applied(&row.id);
                },
            }
        }
        claimed
            .repo
            .record_workspace(&row.id, &claimed.lease, &request.workspace)
            .await?
            .applied(&row.id)?;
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
        let request = &match request.bind_run_bearer(credentials.mcp_token.as_deref()) {
            Ok(bound) => bound,
            Err(error) => {
                tracing::warn!(run_id = %id, %error, "agent run MCP server not mounted");
                let outcome = unexecuted(
                    RunStatus::Failed,
                    ErrorClass::ConnectorUnavailable,
                    &error.to_string(),
                );
                return claimed
                    .repo
                    .finish(id, &claimed.lease, &outcome, None)
                    .await?
                    .applied(id);
            },
        };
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
