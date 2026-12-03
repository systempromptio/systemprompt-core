//! The farm place: a run is a farm task, followed by polling it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use chrono::Utc;
use serde_json::{Map, Value};
use systemprompt_routines::farm::{
    FarmAgentId, FarmClient, FarmLaunch, FarmRunEventKind, FarmRunPhase, FarmRunWatch, FarmTask,
};
use systemprompt_routines::model::{
    QuestionId as RunQuestionId, RoutineFailure, RoutineFailureCode, RoutineQuestion,
    RoutineRunState, RunId,
};
use tokio::sync::broadcast;

use super::exec_error::ExecError;
use super::execution::{ExecOrigin, ExecRef, ExecStart, ExecUpdate};
use crate::members::task_set::TaskSet;

const QUESTION_PREFIX: &str = "q-";

pub(super) async fn start(
    farm: FarmClient,
    start: &ExecStart,
    updates: broadcast::Sender<ExecUpdate>,
    followers: &TaskSet,
    poll: Duration,
) -> Result<ExecRef, ExecError> {
    let launched = match &start.resume {
        Some(ExecRef::Farm(task)) => {
            let parent = farm.task(task).await?;
            farm.reply(&parent, &start.text).await?
        },
        Some(_) => return Err(ExecError::WrongPlace),
        None => farm.launch(&launch_of(start)).await?,
    };
    let task = launched.task_id;
    followers.spawn(
        "routines-farm-follow",
        follow(farm, task.clone(), updates, poll),
    );
    Ok(ExecRef::Farm(task))
}

fn launch_of(start: &ExecStart) -> FarmLaunch {
    let agent = start.agent.as_deref().map(FarmAgentId::new);
    let (prompt, input) = match agent {
        Some(_) => (None, Some(start.text.clone())),
        None => (Some(start.text.clone()), None),
    };
    FarmLaunch {
        prompt,
        agent_id: agent,
        input,
        model: start.model.clone(),
        gateway_identity: Some("user".to_owned()),
        origin_context: start.origin.as_ref().and_then(origin_context),
        ..FarmLaunch::default()
    }
}

// JSON: the farm's origin context is an object it echoes back; the typed
// origin is encoded into it.
fn origin_context(origin: &ExecOrigin) -> Option<Map<String, Value>> {
    match serde_json::to_value(origin) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

async fn follow(
    farm: FarmClient,
    task: RunId,
    updates: broadcast::Sender<ExecUpdate>,
    poll: Duration,
) {
    let mut watch = FarmRunWatch::new(Utc::now());
    loop {
        tokio::time::sleep(poll).await;
        let Ok(read) = farm.task(&task).await else {
            continue;
        };
        let Some(event) = watch.observe(read) else {
            continue;
        };
        let run = ExecRef::Farm(task.clone());
        match event.kind {
            FarmRunEventKind::Asked => {
                if let Some(question) = question_of(&event.task) {
                    // Why: discard-ok: no listener means nobody follows the run.
                    let _sent = updates.send(ExecUpdate::Asked { run, question });
                }
            },
            FarmRunEventKind::Finished => {
                let text = farm
                    .result(&task)
                    .await
                    .ok()
                    .and_then(|result| result.summary);
                // Why: discard-ok: no listener means nobody follows the run.
                let _sent = updates.send(ended(run, &event.task, text));
                return;
            },
            FarmRunEventKind::Started | FarmRunEventKind::Changed => {},
        }
    }
}

fn ended(run: ExecRef, task: &FarmTask, text: Option<String>) -> ExecUpdate {
    let state = match task.phase() {
        FarmRunPhase::Succeeded => RoutineRunState::Ok,
        FarmRunPhase::Cancelled => RoutineRunState::Cancelled,
        _ => RoutineRunState::Failed,
    };
    let failure = (state == RoutineRunState::Failed).then(|| RoutineFailure {
        code: RoutineFailureCode::Failed,
        message: task.failure_reason.clone().unwrap_or_default(),
        retryable: true,
        fields: None,
    });
    ExecUpdate::Ended {
        run,
        state,
        text,
        failure,
    }
}

fn question_of(task: &FarmTask) -> Option<RoutineQuestion> {
    let asked = task.question.as_ref()?;
    Some(RoutineQuestion {
        id: RunQuestionId::try_new(format!("{QUESTION_PREFIX}{}", asked.seq)).ok()?,
        text: asked.text.clone(),
        choices: asked.options.clone().unwrap_or_default(),
        expires: None,
    })
}

pub(super) async fn answer(
    farm: &FarmClient,
    task: &RunId,
    question: &RunQuestionId,
    text: &str,
) -> Result<(), ExecError> {
    let seq = question
        .as_str()
        .strip_prefix(QUESTION_PREFIX)
        .and_then(|seq| seq.parse::<u64>().ok())
        .ok_or(ExecError::NoQuestion)?;
    Ok(farm.answer(task, seq, text).await?)
}
