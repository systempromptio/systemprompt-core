//! The texts of deferred tool loading.
//!
//! They are the `tool_search` tool's description and input schema, the system
//! prompt block that indexes the tool groups an agent holds back, and the
//! results a search or a call to a held-back tool returns.
//!
//! An agent with an `eager` filter is sent only the tools that filter names;
//! the rest are deferred and reach the model through `tool_search`, which
//! loads them into the session's tool list from the next step on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::{Value, json};

pub const CORE_GROUP: &str = "core";
pub const TOOL_SEARCH_DEFAULT_LIMIT: usize = 8;
pub const TOOL_SEARCH_MAX_LIMIT: usize = 20;
pub const GROUP_INDEX_MAX_CHARS: usize = 1500;
pub const GROUP_SAMPLE: usize = 6;
pub const SUMMARY_MAX_CHARS: usize = 160;

pub const TOOL_SEARCH_DESCRIPTION: &str = r"Load more tools. Tools are grouped; the groups not yet loaded are listed in the system prompt under Tool groups. Pass names for exact tools, group for a whole group, or query for keywords. Loaded tools become callable from your next step; then call them directly.";

/// One group of deferred tools: its name and the qualified names of its
/// tools, in the order they are offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolGroup {
    pub name: String,
    pub tools: Vec<String>,
}

// JSON: the tool_search input schema sent to the model provider verbatim.
pub fn tool_search_schema(groups: &[&str]) -> Value {
    let mut group = json!({
        "type": "string",
        "description": "A group from the Tool groups list; loads its tools."
    });
    if !groups.is_empty() {
        group["enum"] = json!(groups);
    }
    json!({
        "type": "object",
        "properties": {
            "query": {
                "type": "string",
                "description": "Keywords matched against tool names and descriptions."
            },
            "group": group,
            "names": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Exact tool names to load."
            },
            "limit": {
                "type": "integer",
                "minimum": 1,
                "maximum": TOOL_SEARCH_MAX_LIMIT,
                "description": "Most tools to load (default 8)."
            }
        },
        "additionalProperties": false
    })
}

pub fn group_index(groups: &[ToolGroup]) -> String {
    let mut index = String::new();
    for (shown, group) in groups.iter().enumerate() {
        let line = group_line(group);
        if index.len() + line.len() + 1 > GROUP_INDEX_MAX_CHARS {
            let rest = groups.len() - shown;
            if !index.is_empty() {
                index.push('\n');
            }
            index.push_str(&format!(
                "- and {rest} more groups; search them with a query"
            ));
            break;
        }
        if !index.is_empty() {
            index.push('\n');
        }
        index.push_str(&line);
    }
    index
}

pub fn groups_block(groups: &[ToolGroup]) -> Option<String> {
    if groups.is_empty() {
        return None;
    }
    Some(format!(
        "# Tool groups\nMore tools are available than are loaded. Load them with the tool_search tool (by group, exact names or keywords) before calling them.\n{}",
        group_index(groups)
    ))
}

fn group_line(group: &ToolGroup) -> String {
    let prefix = common_prefix(&group.tools);
    let sample: Vec<&str> = group
        .tools
        .iter()
        .take(GROUP_SAMPLE)
        .map(|name| &name[prefix.len()..])
        .collect();
    let more = if group.tools.len() > GROUP_SAMPLE {
        ", …"
    } else {
        ""
    };
    let count = group.tools.len();
    if prefix.is_empty() {
        format!("- {} ({count}): {}{more}", group.name, sample.join(", "))
    } else {
        format!(
            "- {} ({count}, {prefix}*): {}{more}",
            group.name,
            sample.join(", ")
        )
    }
}

fn common_prefix(names: &[String]) -> &str {
    let Some((first, rest)) = names.split_first() else {
        return "";
    };
    if rest.is_empty() {
        return "";
    }
    let mut length = first.len();
    for name in rest {
        length = first
            .bytes()
            .zip(name.bytes())
            .take(length)
            .take_while(|(a, b)| a == b)
            .count();
    }
    let cut = first.as_bytes()[..length]
        .iter()
        .rposition(|byte| *byte == b'_')
        .map_or(0, |at| at + 1);
    let prefix = &first[..cut];
    if names.iter().any(|name| name.len() == prefix.len()) {
        return "";
    }
    prefix
}

pub fn summary(description: &str) -> String {
    let line = description
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= SUMMARY_MAX_CHARS {
        return line.to_owned();
    }
    let cut: String = line.chars().take(SUMMARY_MAX_CHARS).collect();
    format!("{cut}…")
}

pub fn tools_loaded(loaded: &[(&str, &str)], already: &[&str]) -> String {
    let mut text = format!(
        "Loaded {} tools. They are callable from your next step; call them directly with arguments that match their schemas.",
        loaded.len()
    );
    for (name, description) in loaded {
        let line = summary(description);
        if line.is_empty() {
            text.push_str(&format!("\n- {name}"));
        } else {
            text.push_str(&format!("\n- {name}: {line}"));
        }
    }
    if !already.is_empty() {
        text.push_str(&format!("\nAlready loaded: {}.", already.join(", ")));
    }
    text
}

pub fn no_tools_matched(groups: &[ToolGroup]) -> String {
    if groups.is_empty() {
        return "No tool matched, and every tool is already loaded.".to_owned();
    }
    format!(
        "No tool matched. Search by one of these groups, by exact names, or with other keywords:\n{}",
        group_index(groups)
    )
}

// JSON: the input schema of the tool the call named, shown to the model once.
pub fn loaded_on_call(name: &str, schema: &Value) -> String {
    format!(
        "The tool {name} was not loaded, so this call did not run. It is now loaded: call it again from your next step with arguments that match this input schema:\n{schema}"
    )
}
