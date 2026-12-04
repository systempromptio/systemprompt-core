//! What finished background work reported, and the background work still
//! running: subagents left running and shell jobs started in the background.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::session::{Message, PartBody, SessionId, ToolState};

use super::state::{MarkKind, PairedReportSource, PairedReportState, SessionRecord};
use super::view::{PairedBackground, PairedBackgroundItem, PairedBackgroundKind};

#[derive(Debug, Default)]
pub(crate) struct Reports {
    pub(crate) subagents: Vec<(String, (PairedReportState, String))>,
    pub(crate) shells: Vec<(String, (PairedReportState, String))>,
}

impl Reports {
    pub(crate) fn subagent(&self, id: &str) -> Option<&(PairedReportState, String)> {
        self.subagents
            .iter()
            .rev()
            .find(|(key, _)| key == id)
            .map(|(_, told)| told)
    }

    pub(crate) fn shell(&self, id: &str) -> Option<&(PairedReportState, String)> {
        self.shells
            .iter()
            .rev()
            .find(|(key, _)| key == id)
            .map(|(_, told)| told)
    }
}

pub(crate) fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub(crate) fn unwrap_report(text: &str) -> String {
    let mut body = text;
    for tag in ["subagent", "shell"] {
        if body.starts_with(&format!("<{tag}"))
            && let Some(end) = body.find('>')
        {
            body = body[end + 1..]
                .strip_prefix('\n')
                .unwrap_or_else(|| &body[end + 1..]);
        }
        if let Some(stripped) = body.strip_suffix(&format!("</{tag}>")) {
            body = stripped.strip_suffix('\n').unwrap_or(stripped);
        }
    }
    body.to_owned()
}

pub(crate) fn reports(record: &SessionRecord) -> Reports {
    let mut found = Reports::default();
    for mark in &record.marks {
        let MarkKind::Report {
            source: Some(source),
            state,
            text,
            ..
        } = &mark.kind
        else {
            continue;
        };
        let told = (state.clone(), unwrap_report(text));
        match source {
            PairedReportSource::Subagent { session_id } => {
                found.subagents.push((session_id.to_string(), told));
            },
            PairedReportSource::Shell { shell_id } => {
                found.shells.push((shell_id.clone(), told));
            },
        }
    }
    found
}

pub(crate) fn background(record: &SessionRecord, reports: &Reports) -> PairedBackground {
    let mut items = Vec::new();
    let calls = record
        .messages
        .iter()
        .filter(|held| matches!(held.message, Message::Assistant(_)))
        .flat_map(|held| held.parts.iter())
        .filter_map(|part| match &part.body {
            PartBody::Tool { tool, state, .. } => Some((tool.as_str(), state.as_ref())),
            _ => None,
        });
    for (tool, state) in calls {
        let ToolState::Completed {
            input,
            metadata,
            output,
            ..
        } = state
        else {
            continue;
        };
        let text = |key: &str| {
            input
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        if tool == "task"
            && metadata.get("status").and_then(serde_json::Value::as_str) == Some("running")
        {
            let child = metadata
                .get("session_id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            if let Some(child) = child.filter(|child| reports.subagent(child).is_none()) {
                let label = text("description").unwrap_or_else(|| "subagent".to_owned());
                items.push(PairedBackgroundItem {
                    kind: PairedBackgroundKind::Subagent,
                    id: child.clone(),
                    label,
                    session_id: SessionId::parse(&child).ok(),
                });
            }
        }
        if tool == "shell"
            && input.get("background").and_then(serde_json::Value::as_bool) == Some(true)
            && let Some(id) = shell_id(output).filter(|id| reports.shell(id).is_none())
        {
            let label = text("command").unwrap_or_else(|| "shell".to_owned());
            items.push(PairedBackgroundItem {
                kind: PairedBackgroundKind::Shell,
                id,
                label,
                session_id: None,
            });
        }
    }
    PairedBackground { items }
}

fn shell_id(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let rest = &line[line.find("shell ID: ")? + "shell ID: ".len()..];
        let id = &rest[..rest.find(')')?];
        (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| id.to_owned())
    })
}
