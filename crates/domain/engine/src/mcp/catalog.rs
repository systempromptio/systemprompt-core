//! The tool catalogue across servers: each tool gets a qualified name that is
//! unique, safe for model APIs and stable for a given set of servers and tools.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};
use systemprompt_identifiers::McpServerId;
use systemprompt_models::mcp::step_metadata::{
    MAX_STEP_METADATA_ENTRIES, MAX_STEP_METADATA_KEY_LEN, MAX_STEP_METADATA_VALUE_LEN,
    STEP_META_KEY, TOOLSET_META_KEY,
};
use systemprompt_models::session::run::{denied, step};

use crate::mcp::title::tool_title;
use crate::mcp::types::{ToolInfo, empty_object_schema};

pub const MAX_QUALIFIED_NAME_LEN: usize = 64;

/// A server tool as the model sees it.
///
/// Its qualified name is `server_tool` with every character outside
/// `[a-zA-Z0-9_-]` replaced by `_`, cut to [`MAX_QUALIFIED_NAME_LEN`], with a
/// numeric suffix when two tools would otherwise collide. Its `title` is the
/// label a person sees: the server's declared title, else the name made
/// readable (see [`tool_title`]). `server_id` is the instance's id of a
/// managed server. `step_metadata` holds the scalar entries the server
/// declared under [`STEP_META_KEY`] in the tool's `_meta`, bounded and
/// without the engine's own step keys (see `session::run::step`). `group`
/// is the toolset the server names under [`TOOLSET_META_KEY`] in the tool's
/// `_meta`, else the tool name's first `_`-separated segment, else the
/// server; it groups the tool when an agent defers it.
#[derive(Debug, Clone, PartialEq)]
pub struct McpTool {
    pub server: String,
    pub server_id: Option<McpServerId>,
    pub name: String,
    pub qualified_name: String,
    pub title: String,
    pub description: String,
    pub input_schema: Value,
    // JSON: an MCP tool declares its step metadata as free-form JSON in its _meta.
    pub step_metadata: Map<String, Value>,
    pub group: String,
}

pub fn qualify(server: &str, tool: &str) -> String {
    let mut name = String::with_capacity(server.len() + tool.len() + 1);
    name.push_str(&sanitize(server));
    name.push('_');
    name.push_str(&sanitize(tool));
    name.truncate(MAX_QUALIFIED_NAME_LEN);
    name
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// JSON: a tool's open `_meta` object; only a string under TOOLSET_META_KEY is
// read.
fn tool_group(server: &str, tool: &ToolInfo) -> String {
    let declared = tool
        .meta
        .as_ref()
        .and_then(|meta| meta.get(TOOLSET_META_KEY))
        .and_then(Value::as_str)
        .map(sanitize)
        .filter(|toolset| !toolset.trim_matches('_').is_empty());
    let group = declared.unwrap_or_else(|| match tool.name.split_once('_') {
        Some((head, _)) if !head.is_empty() => sanitize(head),
        _ => sanitize(server),
    });
    group.to_lowercase()
}

fn unique(base: String, taken: &HashSet<String>) -> String {
    if !taken.contains(&base) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let suffix = format!("_{n}");
        let mut candidate = base.clone();
        candidate.truncate(MAX_QUALIFIED_NAME_LEN.saturating_sub(suffix.len()));
        candidate.push_str(&suffix);
        if !taken.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

// JSON: a tool's input schema is JSON Schema, handed to the model as an object
// schema.
fn normalize_schema(schema: &Value) -> Value {
    match schema {
        Value::Object(object) => {
            let mut object: Map<String, Value> = object.clone();
            object
                .entry("type")
                .or_insert_with(|| Value::from("object"));
            Value::Object(object)
        },
        _ => empty_object_schema(),
    }
}

const ENGINE_STEP_KEYS: [&str; 13] = [
    step::SKILL,
    denied::KEY,
    denied::REASON,
    denied::FEEDBACK,
    "session_id",
    "agent",
    "todos",
    "server",
    "tool",
    "title",
    "truncated",
    "structured",
    "references",
];

// JSON: a tool's open `_meta` object; only the scalar entries of the object
// under STEP_META_KEY are kept, the rest is ignored.
fn declared_step_metadata(meta: Option<&Value>) -> Map<String, Value> {
    let Some(Value::Object(declared)) = meta.and_then(|meta| meta.get(STEP_META_KEY)) else {
        return Map::new();
    };
    declared
        .iter()
        .filter(|(key, value)| admissible_step_entry(key, value))
        .take(MAX_STEP_METADATA_ENTRIES)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

// JSON: one entry of a tool's free-form _meta step metadata.
fn admissible_step_entry(key: &str, value: &Value) -> bool {
    let key_fits = !key.is_empty()
        && key.len() <= MAX_STEP_METADATA_KEY_LEN
        && !key.chars().any(char::is_control)
        && !ENGINE_STEP_KEYS.contains(&key);
    let scalar = match value {
        Value::Bool(_) | Value::Number(_) => true,
        Value::String(text) => {
            text.len() <= MAX_STEP_METADATA_VALUE_LEN && !text.chars().any(char::is_control)
        },
        Value::Null | Value::Array(_) | Value::Object(_) => false,
    };
    key_fits && scalar
}

#[derive(Debug, Default)]
pub(crate) struct Catalog {
    tools: Vec<McpTool>,
    index: HashMap<String, usize>,
}

impl Catalog {
    pub(crate) fn build<'a>(
        servers: impl IntoIterator<Item = (&'a str, Option<&'a McpServerId>, &'a [ToolInfo])>,
    ) -> Self {
        let mut tools = Vec::new();
        let mut taken = HashSet::new();
        for (server, server_id, listed) in servers {
            for tool in listed {
                let qualified_name = unique(qualify(server, &tool.name), &taken);
                taken.insert(qualified_name.clone());
                tools.push(McpTool {
                    server: server.to_owned(),
                    server_id: server_id.cloned(),
                    name: tool.name.clone(),
                    qualified_name,
                    title: tool_title(tool),
                    description: tool
                        .description
                        .clone()
                        .or_else(|| tool.title.clone())
                        .unwrap_or_default(),
                    input_schema: normalize_schema(&tool.input_schema),
                    step_metadata: declared_step_metadata(tool.meta.as_ref()),
                    group: tool_group(server, tool),
                });
            }
        }
        let index = tools
            .iter()
            .enumerate()
            .map(|(i, tool)| (tool.qualified_name.clone(), i))
            .collect();
        Self { tools, index }
    }

    pub(crate) fn tools(&self) -> &[McpTool] {
        &self.tools
    }

    pub(crate) fn get(&self, qualified_name: &str) -> Option<&McpTool> {
        self.index
            .get(qualified_name)
            .and_then(|&i| self.tools.get(i))
    }
}
