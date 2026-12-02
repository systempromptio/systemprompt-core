//! [`RepositoryRunLauncher`]: the `AgentRunLauncher` an A2A server queues
//! task-backed runs through.
//!
//! `enqueue` decodes the opaque request as a [`RunRequest`], admits its origin
//! against the declared [`RunOrigins`] (an undeclared origin is refused) and
//! inserts a queued run carrying the task and context; the run's claim loop
//! takes it from there. `cancel` records the request for a running run and
//! cancels a still-queued one outright, together with its task. `updates_after`
//! maps the run's events past a `seq` through [`task_events`] for a streaming
//! client, and reports the run finished once it is terminal and drained.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{AgentRunId, TaskId};
use systemprompt_models::a2a::TaskState;
use systemprompt_traits::{AgentRunLaunch, AgentRunLaunchError, AgentRunLauncher, AgentRunUpdates};

use crate::a2a::{TaskUpdate, final_status, task_events};
use crate::contract::RunOrigins;
use crate::error::AgentRunsError;
use crate::repository::{AgentRunRepository, NewAgentRun};
use crate::request::RunRequest;

const UPDATE_PAGE: i64 = 200;

// JSON: A2A `StreamResponse` frames cross the launcher trait as JSON.
fn frame(update: TaskUpdate) -> Result<serde_json::Value, AgentRunLaunchError> {
    serde_json::to_value(update.into_stream_response()).map_err(AgentRunLaunchError::unavailable)
}

#[derive(Debug, Clone)]
pub struct RepositoryRunLauncher {
    repo: AgentRunRepository,
    origins: Arc<RunOrigins>,
}

impl RepositoryRunLauncher {
    #[must_use]
    pub const fn new(repo: AgentRunRepository, origins: Arc<RunOrigins>) -> Self {
        Self { repo, origins }
    }
}

#[async_trait]
impl AgentRunLauncher for RepositoryRunLauncher {
    async fn enqueue(&self, launch: AgentRunLaunch) -> Result<AgentRunId, AgentRunLaunchError> {
        let request: RunRequest =
            serde_json::from_value(launch.request).map_err(AgentRunLaunchError::InvalidRequest)?;
        let origin = self.origins.admit(&launch.origin_kind).ok_or_else(|| {
            AgentRunLaunchError::unavailable(AgentRunsError::UndeclaredOrigin {
                origin: launch.origin_kind.clone(),
            })
        })?;
        let id = AgentRunId::generate();
        self.repo
            .insert_run(NewAgentRun {
                id: &id,
                origin: &origin,
                origin_id: launch.origin_id.as_str(),
                user_id: &launch.user_id,
                request: &request,
                not_before: None,
                task_id: Some(&launch.task_id),
                context_id: Some(&launch.context_id),
            })
            .await
            .map_err(AgentRunLaunchError::unavailable)?;
        Ok(id)
    }

    async fn cancel(&self, run_id: &AgentRunId) -> Result<(), AgentRunLaunchError> {
        self.repo
            .update_cancel_requested(run_id)
            .await
            .map_err(AgentRunLaunchError::unavailable)?;
        self.repo
            .cancel_queued(run_id)
            .await
            .map_err(AgentRunLaunchError::unavailable)?;
        Ok(())
    }

    async fn run_for_task(
        &self,
        task_id: &TaskId,
    ) -> Result<Option<AgentRunId>, AgentRunLaunchError> {
        self.repo
            .find_run_for_task(task_id)
            .await
            .map_err(AgentRunLaunchError::unavailable)
    }

    async fn updates_after(
        &self,
        run_id: &AgentRunId,
        after_seq: i64,
    ) -> Result<AgentRunUpdates, AgentRunLaunchError> {
        let row = self
            .repo
            .find_run(run_id)
            .await
            .map_err(AgentRunLaunchError::unavailable)?
            .ok_or_else(|| AgentRunLaunchError::NotFound(run_id.clone()))?;
        let status = row.status;
        let events = self
            .repo
            .list_events_after(run_id, after_seq, UPDATE_PAGE)
            .await
            .map_err(AgentRunLaunchError::unavailable)?;
        let (Some(task_id), Some(context_id)) = (row.task_id, row.context_id) else {
            return Ok(AgentRunUpdates {
                last_seq: after_seq,
                finished: true,
                ..AgentRunUpdates::default()
            });
        };

        let mut frames = Vec::new();
        for event in &events {
            for update in task_events(run_id, &task_id, &context_id, event) {
                frames.push(frame(update)?);
            }
        }
        let finished = status.is_terminal() && events.is_empty();
        let closing = if finished {
            let state = TaskState::from(status);
            Some(frame(final_status(&task_id, &context_id, state))?)
        } else {
            None
        };
        Ok(AgentRunUpdates {
            frames,
            last_seq: events.last().map_or(after_seq, |event| event.seq),
            finished,
            final_status: closing,
        })
    }
}
