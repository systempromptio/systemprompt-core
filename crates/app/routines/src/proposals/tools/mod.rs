//! The scheduled-task tools a conversation calls, as engine tools over a
//! [`ProposalDesk`].
//!
//! A tool turns the model's input into a [`ChatRequest`] and waits on the
//! desk: a card the person answers (propose, update, delete, run), or a quick
//! answer from the window that gives up after [`QUICK_WAIT`]. Nothing here
//! changes a routine. `Tool` is the engine's `dyn` contract, hence
//! `#[async_trait]` on its impl.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod schema;
mod specs;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
// JSON: the engine hands a tool the model's input as JSON, checked against the
// tool's schema before it is typed here.
use serde_json::{Map, Value, json};
use systemprompt_engine::tools::{Tool, ToolContext, ToolError, ToolOutput};

pub use self::specs::{TOOL_SPECS, ToolSpec, description_of};
use super::desk::ProposalDesk;
use crate::model::{ChatAnswer, ChatRequest, ChatRequestId, ChatRequestKind, ChatSessionId};

pub const QUICK_WAIT: Duration = Duration::from_secs(10);
pub const CLOSED: &str =
    "The app did not answer: scheduled tasks can be managed only while the app is open.";
const INPUT_REFUSED: &str = "The input is not a scheduled task this tool takes.";

/// Why a tool's input is not a request.
#[derive(Debug, thiserror::Error)]
pub enum ProposalRequestError {
    #[error("the input does not have the shape of its tool")]
    Shape(#[from] serde_json::Error),
    #[error("an id in the input is empty")]
    EmptyId(#[from] crate::RoutinesError),
}

pub fn routine_tools(desk: &ProposalDesk) -> Vec<Arc<dyn Tool>> {
    TOOL_SPECS
        .iter()
        .map(|spec| -> Arc<dyn Tool> {
            Arc::new(RoutineTool {
                spec: *spec,
                desk: desk.clone(),
            })
        })
        .collect()
}

// JSON: the model's tool input, already checked against the tool's schema.
pub fn request_of(
    kind: ChatRequestKind,
    id: ChatRequestId,
    session: ChatSessionId,
    input: Value,
) -> Result<ChatRequest, ProposalRequestError> {
    let mut request = ChatRequest {
        id,
        session,
        kind,
        proposal: None,
        routine: None,
        changes: None,
        settings: None,
    };
    let mut fields: Map<String, Value> = match input {
        Value::Object(fields) => fields,
        _ => Map::new(),
    };
    match kind {
        ChatRequestKind::Propose => {
            request.proposal = Some(Some(serde_json::from_value(Value::Object(fields))?));
        },
        ChatRequestKind::Update => {
            request.routine = Some(Some(routine_of(&mut fields)?));
            request.changes = Some(Some(serde_json::from_value(Value::Object(fields))?));
        },
        ChatRequestKind::Get
        | ChatRequestKind::Delete
        | ChatRequestKind::Pause
        | ChatRequestKind::Resume
        | ChatRequestKind::Run => request.routine = Some(Some(routine_of(&mut fields)?)),
        ChatRequestKind::List
        | ChatRequestKind::Running
        | ChatRequestKind::Events
        | ChatRequestKind::Settings => {},
    }
    Ok(request)
}

pub async fn settle(desk: &ProposalDesk, request: ChatRequest, waits: bool) -> ChatAnswer {
    let id = request.id.clone();
    let closed = |id| ChatAnswer {
        id,
        text: CLOSED.to_owned(),
        error: true,
    };
    if waits {
        return desk
            .ask(request)
            .await
            .unwrap_or_else(|_withdrawn| closed(id));
    }
    match tokio::time::timeout(QUICK_WAIT, desk.ask(request)).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) | Err(_) => closed(id),
    }
}

// JSON: the tool input's fields, from which the task id is taken.
fn routine_of(fields: &mut Map<String, Value>) -> Result<String, ProposalRequestError> {
    let id = match fields.remove("id") {
        Some(Value::String(id)) if !id.is_empty() => id,
        _ => {
            return Err(ProposalRequestError::EmptyId(
                crate::RoutinesError::EmptyId { kind: "task id" },
            ));
        },
    };
    Ok(id)
}

struct RoutineTool {
    spec: ToolSpec,
    desk: ProposalDesk,
}

#[async_trait]
impl Tool for RoutineTool {
    fn name(&self) -> &str {
        self.spec.name
    }

    fn description(&self) -> String {
        description_of(&self.spec)
    }

    // JSON: the engine's tool contract carries the schema as JSON Schema.
    fn schema(&self) -> Value {
        schema::schema_of(self.spec.kind)
    }

    // JSON: the model's tool input arrives as JSON and is checked against the
    // schema here.
    async fn run(&self, mut input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        systemprompt_engine::tools::validate(&self.schema(), &mut input)?;
        let id = ChatRequestId::try_new(ctx.call_id.as_str())
            .map_err(|error| ToolError::caused(INPUT_REFUSED, error))?;
        let session = ChatSessionId::try_new(ctx.session_id.as_str())
            .map_err(|error| ToolError::caused(INPUT_REFUSED, error))?;
        let request = request_of(self.spec.kind, id, session, input)
            .map_err(|error| ToolError::caused(INPUT_REFUSED, error))?;
        let answer = tokio::select! {
            () = ctx.cancel.cancelled() => return Err(ToolError::Aborted),
            answer = settle(&self.desk, request, self.spec.waits) => answer,
        };
        Ok(ToolOutput::new(self.spec.title, answer.text)
            .with_metadata(json!({ "error": answer.error })))
    }
}
