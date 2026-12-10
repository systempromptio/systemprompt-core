//! The grouping rules as one table: which block each kind of thing becomes.
//!
//! | rule | from | to |
//! | --- | --- | --- |
//! | text | assistant text | `Text`, shown as it streams |
//! | reasoning | assistant reasoning | `Reasoning`, collapsed, with how long it took |
//! | tools | consecutive tool calls | one `ToolGroup` per run; anything between ends the run |
//! | diff | `edit`, `write` and `patch` calls | one `DiffSummary` per turn |
//! | subagent | a `task` call or a subtask part | `Subagent`, opening the child read-only |
//! | background | a subagent or shell left running | the session's background bar |
//! | permission | a permission request | `Permission` while it waits, then a mark on the call |
//! | question | the `question` or `plan_present` tool and its form | `Question` |
//! | todos | `todo` calls | `Todos`: the session's latest list only |
//! | compaction | a compaction request and its summary | `Compaction` |
//! | retry | a step waiting to retry | `Retry` |
//! | error | a failed step or turn | `Error`; an interruption is a turn status |
//! | unknown | any other part | `Unknown`, never a crash |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

// JSON: a tool call's input is the tool's own JSON, as the model sent it.
use serde_json::Value;
use systemprompt_models::session::run::PLAN_TOOL;

/// Where a tool call goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairedRoute {
    Tool,
    Diff,
    Subagent,
    Todos,
    Question,
}

#[must_use]
pub fn paired_route(tool: &str) -> PairedRoute {
    match tool {
        "edit" | "write" | "patch" => PairedRoute::Diff,
        "task" => PairedRoute::Subagent,
        "todo" => PairedRoute::Todos,
        "question" | PLAN_TOOL => PairedRoute::Question,
        _ => PairedRoute::Tool,
    }
}

// JSON: a tool call's input is the tool's own JSON, as the model sent it.
#[must_use]
pub fn paired_label(tool: &str, input: &Value) -> String {
    const KEYS: [&str; 7] = [
        "description",
        "path",
        "filePath",
        "pattern",
        "command",
        "url",
        "query",
    ];
    KEYS.iter()
        .find_map(|key| {
            input
                .get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        })
        .map_or_else(|| tool.to_owned(), |detail| format!("{tool} {detail}"))
}
