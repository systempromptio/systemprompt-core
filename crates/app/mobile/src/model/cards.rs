//! The cards the rules build from single calls: the latest todo list,
//! subagents, questions and compactions.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

// JSON: a tool call's input and metadata are the tool's own JSON.
use serde_json::Value;
use systemprompt_models::session::run::{PlanDecision, PlanProposal};
use systemprompt_models::session::{MessageWithParts, PartBody, SessionId, ToolState};

use super::blocks::{Call, input, metadata};
use super::reports::{Reports, count, unwrap_report};
use super::state::{PairedModel, PairedReportState, PairedSettle, SessionRecord};
use super::view_cards::{
    PairedBlock, PairedChoice, PairedCompaction, PairedCompactionReason, PairedQuestion,
    PairedQuestionStatus, PairedSubagentState, PairedTodo, PairedTodoStatus,
};

pub(crate) fn todos(call: Call<'_>) -> PairedBlock {
    let items: Vec<PairedTodo> = input(call.state)
        .get("todos")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    let content = item.get("content")?.as_str()?.to_owned();
                    let status = match item.get("status").and_then(Value::as_str) {
                        Some("in_progress") => PairedTodoStatus::InProgress,
                        Some("completed") => PairedTodoStatus::Completed,
                        Some("cancelled") => PairedTodoStatus::Cancelled,
                        _ => PairedTodoStatus::Pending,
                    };
                    Some(PairedTodo { content, status })
                })
                .collect()
        })
        .unwrap_or_default();
    let done = count(
        items
            .iter()
            .filter(|item| item.status == PairedTodoStatus::Completed)
            .count(),
    );
    PairedBlock::Todos {
        total: count(items.len()),
        done,
        items,
    }
}

// JSON: a tool call's input and metadata are the engine store's free-form JSON
// (`systemprompt_models::session::ToolState`); each rule reads the keys it
// knows.
fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn subagent(call: Call<'_>, reports: &Reports) -> PairedBlock {
    let child = metadata(call.state, "session_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let told = child.as_deref().and_then(|child| reports.subagent(child));
    let state = match call.state {
        ToolState::Error { .. } => PairedSubagentState::Error,
        ToolState::Pending { .. } | ToolState::Running { .. } => PairedSubagentState::Running,
        ToolState::Completed { .. }
            if metadata(call.state, "status").and_then(Value::as_str) == Some("running") =>
        {
            match told {
                Some((PairedReportState::Completed, _)) => PairedSubagentState::Completed,
                Some(_) => PairedSubagentState::Error,
                None => PairedSubagentState::Background,
            }
        },
        ToolState::Completed { .. } => PairedSubagentState::Completed,
    };
    let output = match (state, call.state) {
        (
            PairedSubagentState::Completed | PairedSubagentState::Error,
            ToolState::Completed { output, .. },
        ) => told
            .map(|(_, text)| text.clone())
            .or_else(|| (!output.is_empty()).then(|| unwrap_report(output))),
        (PairedSubagentState::Completed | PairedSubagentState::Error, _) => {
            told.map(|(_, text)| text.clone())
        },
        _ => None,
    };
    let input = input(call.state);
    PairedBlock::Subagent {
        id: call.id.to_owned(),
        session_id: child
            .as_deref()
            .and_then(|child| SessionId::parse(child).ok()),
        agent: text_of(input, "agent"),
        description: text_of(input, "description"),
        state,
        output,
    }
}

pub(crate) fn subtask(
    id: &str,
    agent: &str,
    description: &str,
    child: Option<&SessionId>,
) -> PairedBlock {
    PairedBlock::Subagent {
        id: id.to_owned(),
        session_id: child.cloned(),
        agent: agent.to_owned(),
        description: description.to_owned(),
        state: PairedSubagentState::Running,
        output: None,
    }
}

// JSON: the questions a call put, as the question tool's input writes them; a
// plan call is the one question its plan is put as.
fn asked(call: Call<'_>) -> Vec<Value> {
    let written = input(call.state);
    let questions = written.get("questions").and_then(Value::as_array);
    if let Some(questions) = questions {
        return questions.clone();
    }
    let plan = PlanProposal {
        title: text_of(written, "title"),
        markdown: text_of(written, "plan"),
    };
    if plan.markdown.is_empty() {
        return Vec::new();
    }
    serde_json::to_value(plan.question())
        .ok()
        .into_iter()
        .collect()
}

pub(crate) fn question(model: &PairedModel, call: Call<'_>) -> PairedBlock {
    let asked = asked(call);
    let questions = asked
        .iter()
        .enumerate()
        .map(|(index, item)| PairedQuestion {
            key: format!("q{index}"),
            header: item
                .get("header")
                .and_then(Value::as_str)
                .map(str::to_owned),
            question: text_of(item, "question"),
            options: item
                .get("options")
                .and_then(Value::as_array)
                .map(|options| {
                    options
                        .iter()
                        .map(|option| PairedChoice {
                            label: text_of(option, "label"),
                            description: option
                                .get("description")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            multiple: item.get("multiple").and_then(Value::as_bool) == Some(true),
            plan: item
                .get("plan")
                .map(|plan| text_of(plan, "plan"))
                .filter(|plan| !plan.is_empty()),
        })
        .collect();
    let form = model.questions.iter().find(|held| {
        held.ask
            .call_id
            .as_ref()
            .is_some_and(|id| id.as_str() == call.id)
    });
    let answers: Option<Vec<Vec<String>>> = match call.state {
        ToolState::Completed { output, .. } => metadata(call.state, "answers")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .or_else(|| PlanDecision::from_output(output).map(|decision| decision.answers())),
        _ => None,
    };
    let status = if answers.is_some() {
        PairedQuestionStatus::Answered
    } else if matches!(call.state, ToolState::Error { .. })
        || form.is_some_and(|held| held.settled == Some(PairedSettle::Cancelled))
    {
        PairedQuestionStatus::Cancelled
    } else if form.is_some_and(|held| held.settled == Some(PairedSettle::Answered)) {
        PairedQuestionStatus::Answered
    } else {
        PairedQuestionStatus::Pending
    };
    let form_id = (status == PairedQuestionStatus::Pending)
        .then(|| form.map(|held| held.ask.id.to_string()))
        .flatten();
    PairedBlock::Question {
        id: call.id.to_owned(),
        form_id,
        status,
        questions,
        answers,
    }
}

pub(crate) fn compaction(record: &SessionRecord, held: &MessageWithParts) -> Option<PairedBlock> {
    let auto = held.parts.iter().find_map(|part| match part.body {
        PartBody::Compaction { auto } => Some(auto),
        _ => None,
    })?;
    let summary = record.messages.iter().find(|other| {
        other
            .message
            .as_assistant()
            .is_some_and(|reply| reply.system && &reply.parent_id == held.message.id())
    });
    let reply = summary.and_then(|other| other.message.as_assistant());
    let status = match reply {
        Some(reply) if reply.error.is_some() => PairedCompaction::Failed,
        Some(reply) if reply.completed_at.is_some() => PairedCompaction::Completed,
        _ => PairedCompaction::Running,
    };
    let text = summary
        .map(|other| {
            other
                .parts
                .iter()
                .filter_map(|part| match &part.body {
                    PartBody::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|text| !text.is_empty() && status == PairedCompaction::Completed);
    let reason = if auto {
        PairedCompactionReason::Auto
    } else {
        PairedCompactionReason::Manual
    };
    Some(PairedBlock::Compaction {
        status,
        reason,
        summary: text,
    })
}
