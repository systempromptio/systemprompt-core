//! The blocks the grouping rules build from calls: tool groups with their
//! approvals, the turn's change card, the latest todo list, subagent and
//! question cards, compactions, and the permission cards still waiting.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

// JSON: a tool call's input and metadata are the tool's own JSON.
use serde_json::Value;
use systemprompt_models::session::{CallId, SessionId, ToolState};

use super::cards::{question, subagent, todos};
use super::reports::{Reports, count};
use super::rules::{self, PairedRoute};
use super::state::{PairedModel, PairedReply, SessionRecord};
use super::turns::Raw;
use super::view::{PairedTurn, PairedTurnStatus};
use super::view_cards::{
    PairedApproval, PairedBlock, PairedDiffFile, PairedFileChange, PairedTool, PairedToolStatus,
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Call<'a> {
    pub(crate) id: &'a str,
    pub(crate) name: &'a str,
    pub(crate) state: &'a ToolState,
}

type Built<'a> = (PairedTurn, Vec<Raw<'a>>, Option<PairedTurnStatus>);

pub(crate) fn finish(
    model: &PairedModel,
    record: &SessionRecord,
    reports: &Reports,
    built: Vec<Built<'_>>,
) -> Vec<PairedTurn> {
    // Why: only the latest todo list of the session is drawn.
    let latest = built
        .iter()
        .enumerate()
        .flat_map(|(at, (_, raw, _))| {
            raw.iter()
                .enumerate()
                .map(move |(index, block)| (at, index, block))
        })
        .filter(|(_, _, block)| matches!(block, Raw::Call(PairedRoute::Todos, _)))
        .map(|(at, index, _)| (at, index))
        .next_back();
    let total = built.len();
    let mut turns: Vec<(PairedTurn, Vec<&str>)> = built
        .into_iter()
        .enumerate()
        .map(|(at, (mut view, raw, ended))| {
            let calls = raw
                .iter()
                .filter_map(|block| match block {
                    Raw::Call(_, call) => Some(call.id),
                    Raw::Block(_) => None,
                })
                .collect();
            view.blocks = blocks(model, record, reports, raw, |index| {
                latest == Some((at, index))
            });
            view.status = ended.unwrap_or(if at + 1 == total && record.running {
                PairedTurnStatus::Running
            } else {
                PairedTurnStatus::Done
            });
            (view, calls)
        })
        .collect();
    for held in model
        .permissions
        .iter()
        .filter(|held| held.ask.session_id == record.session.id && held.reply.is_none())
    {
        let call = held.ask.call_id.as_ref().map(CallId::as_str);
        let owner = turns
            .iter()
            .position(|(_, calls)| call.is_some_and(|call| calls.contains(&call)))
            .or_else(|| turns.len().checked_sub(1));
        if let Some(owner) = owner {
            turns[owner].0.blocks.push(PairedBlock::Permission {
                id: held.ask.id.to_string(),
                action: held.ask.action.clone(),
                resources: held.ask.resources.clone(),
                message: held.ask.message.clone(),
                tool: call.map(str::to_owned),
            });
        }
    }
    turns.into_iter().map(|(view, _)| view).collect()
}

fn blocks(
    model: &PairedModel,
    record: &SessionRecord,
    reports: &Reports,
    raw: Vec<Raw<'_>>,
    latest: impl Fn(usize) -> bool,
) -> Vec<PairedBlock> {
    let mut out = Vec::new();
    let mut files: Vec<PairedDiffFile> = Vec::new();
    for (index, block) in raw.into_iter().enumerate() {
        let (route, call) = match block {
            Raw::Block(block) => {
                out.push(block);
                continue;
            },
            Raw::Call(route, call) => (route, call),
        };
        match route {
            PairedRoute::Tool | PairedRoute::Diff => {
                if route == PairedRoute::Diff {
                    changed(&mut files, call);
                }
                group(&mut out, tool(model, &record.session.id, call));
            },
            PairedRoute::Todos => {
                if latest(index) {
                    out.push(todos(call));
                }
            },
            PairedRoute::Subagent => out.push(subagent(call, reports)),
            PairedRoute::Question => out.push(question(model, call)),
        }
    }
    if !files.is_empty() {
        let additions = files.iter().map(|file| file.additions).sum();
        let deletions = files.iter().map(|file| file.deletions).sum();
        out.push(PairedBlock::DiffSummary {
            files,
            additions,
            deletions,
        });
    }
    out
}

fn group(out: &mut Vec<PairedBlock>, item: PairedTool) {
    if let Some(PairedBlock::ToolGroup {
        tools,
        running,
        failed,
    }) = out.last_mut()
    {
        tools.push(item);
        *running = count(
            tools
                .iter()
                .filter(|tool| tool.status == PairedToolStatus::Running)
                .count(),
        );
        *failed = count(
            tools
                .iter()
                .filter(|tool| tool.status == PairedToolStatus::Error)
                .count(),
        );
        return;
    }
    let running = u32::from(item.status == PairedToolStatus::Running);
    let failed = u32::from(item.status == PairedToolStatus::Error);
    out.push(PairedBlock::ToolGroup {
        tools: vec![item],
        running,
        failed,
    });
}

fn tool(model: &PairedModel, session: &SessionId, call: Call<'_>) -> PairedTool {
    let name = if call.name.is_empty() {
        "tool"
    } else {
        call.name
    };
    let request = model.permissions.iter().find(|held| {
        &held.ask.session_id == session
            && held
                .ask
                .call_id
                .as_ref()
                .is_some_and(|id| id.as_str() == call.id)
    });
    let (status, error, output) = match call.state {
        ToolState::Completed { output, .. } => (
            PairedToolStatus::Done,
            None,
            Some(output.clone()).filter(|text| !text.is_empty()),
        ),
        ToolState::Error { error, .. } => (PairedToolStatus::Error, Some(error.clone()), None),
        ToolState::Pending { .. } | ToolState::Running { .. } => {
            (PairedToolStatus::Running, None, None)
        },
    };
    PairedTool {
        id: call.id.to_owned(),
        name: name.to_owned(),
        label: rules::paired_label(name, input(call.state)),
        status,
        approval: request.map(|held| match held.reply {
            None => PairedApproval::Waiting,
            Some(PairedReply::Reject) => PairedApproval::Rejected,
            Some(_) => PairedApproval::Granted,
        }),
        error,
        output,
    }
}

static EMPTY: Value = Value::Null;

// JSON: a tool call's input and metadata are the engine store's free-form JSON
// (`systemprompt_models::session::ToolState`); each rule reads the keys it
// knows.
pub(crate) const fn input(state: &ToolState) -> &Value {
    match state {
        ToolState::Pending { .. } => &EMPTY,
        _ => state.input(),
    }
}

// JSON: a tool call's input and metadata are the engine store's free-form JSON
// (`systemprompt_models::session::ToolState`); each rule reads the keys it
// knows.
pub(crate) fn metadata<'a>(state: &'a ToolState, key: &str) -> Option<&'a Value> {
    systemprompt_models::session::transcript::metadata(state).and_then(|map| map.get(key))
}

fn changed(files: &mut Vec<PairedDiffFile>, call: Call<'_>) {
    let ToolState::Completed { input, output, .. } = call.state else {
        return;
    };
    let found: Vec<PairedDiffFile> = metadata(call.state, "files")
        .and_then(Value::as_array)
        .map_or_else(
            || written(input, output),
            |reported| reported.iter().filter_map(reported_file).collect(),
        );
    for file in found {
        match files.iter_mut().find(|held| held.file == file.file) {
            Some(held) => {
                held.additions += file.additions;
                held.deletions += file.deletions;
            },
            None => files.push(file),
        }
    }
}

// JSON: a tool call's input and metadata are the engine store's free-form JSON
// (`systemprompt_models::session::ToolState`); each rule reads the keys it
// knows.
fn reported_file(item: &Value) -> Option<PairedDiffFile> {
    let number = |key: &str| item.get(key).and_then(Value::as_u64).unwrap_or(0);
    let status = match item.get("status").and_then(Value::as_str) {
        Some("added") => PairedFileChange::Added,
        Some("deleted") => PairedFileChange::Deleted,
        _ => PairedFileChange::Modified,
    };
    Some(PairedDiffFile {
        file: item.get("file")?.as_str()?.to_owned(),
        additions: number("additions"),
        deletions: number("deletions"),
        status,
    })
}

// JSON: a tool call's input and metadata are the engine store's free-form JSON
// (`systemprompt_models::session::ToolState`); each rule reads the keys it
// knows.
fn written(input: &Value, output: &str) -> Vec<PairedDiffFile> {
    let (Some(path), Some(content)) = (
        input.get("path").and_then(Value::as_str),
        input.get("content").and_then(Value::as_str),
    ) else {
        return Vec::new();
    };
    let lines: Vec<&str> = content.split('\n').collect();
    let additions = lines
        .iter()
        .enumerate()
        .filter(|(at, line)| !line.is_empty() || at + 1 < lines.len())
        .count();
    let status = if output.starts_with("Created") {
        PairedFileChange::Added
    } else {
        PairedFileChange::Modified
    };
    vec![PairedDiffFile {
        file: path.to_owned(),
        additions: additions as u64,
        deletions: 0,
        status,
    }]
}
