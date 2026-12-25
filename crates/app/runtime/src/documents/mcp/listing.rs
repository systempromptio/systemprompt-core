//! The `tools/list` shape of the document tools.
//!
//! Descriptions are one line and the working detail lives in
//! `documents_guide`, so the list stays small. Edit ops are listed by name
//! with their fields left open; the `editing` topic carries their shapes,
//! and `documents_create` lists its ops as a plain array. An id property
//! (`*_id`, `*_revision`) with no `type` is a string: every id is one, so
//! the schema leaves that type implied; every other string keeps it.
//! A tool advertises no output schema and no `_meta`, since results arrive as
//! summary text and untagged structured content.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;
use std::sync::Arc;

use rmcp::model::Tool;
use serde_json::{Map, Value as JsonValue, json};
use systemprompt_mcp::McpToolHandler;

#[cfg(feature = "notifications")]
use super::InboxHandler;
use super::{
    AccessHandler, CommentHandler, CopyHandler, CreateHandler, DocumentsMcpTools, EditHandler,
    ExportHandler, FolderHandler, GuideHandler, HistoryHandler, ImportHandler, ListHandler,
    PeopleHandler, ProposalsHandler, ReadHandler, SearchHandler, ShareHandler, SubjectsHandler,
    TrashHandler, UntrashHandler, UpdateHandler, UploadHandler,
};

const OP_NAMES: [&str; 11] = [
    "replace_text",
    "insert_after",
    "delete",
    "str_replace",
    "set_cells",
    "insert_slide",
    "set_text",
    "set_html",
    "move_shape",
    "resize_shape",
    "delete_shape",
];

// JSON: MCP tool `inputSchema` — the ops array is described in the guide.
fn ops_schema() -> JsonValue {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": { "op": { "enum": OP_NAMES } },
            "required": ["op"]
        }
    })
}

// JSON: walks an arbitrary JSON Schema document for $ref strings
fn refs(value: &JsonValue, out: &mut BTreeSet<String>) {
    match value {
        JsonValue::Object(map) => {
            for (key, inner) in map {
                if key == "$ref"
                    && let Some(target) = inner.as_str().and_then(|r| r.rsplit('/').next())
                {
                    out.insert(target.to_owned());
                }
                refs(inner, out);
            }
        },
        JsonValue::Array(items) => items.iter().for_each(|item| refs(item, out)),
        _ => {},
    }
}

// JSON: edits the schemars output in place; the schema has no typed shape
fn prune_definitions(schema: &mut Map<String, JsonValue>) {
    for key in ["$defs", "definitions"] {
        let Some(JsonValue::Object(mut defs)) = schema.remove(key) else {
            continue;
        };
        loop {
            let mut used = BTreeSet::new();
            refs(&JsonValue::Object(schema.clone()), &mut used);
            refs(&JsonValue::Object(defs.clone()), &mut used);
            let before = defs.len();
            defs.retain(|name, _| used.contains(name));
            if defs.len() == before {
                break;
            }
        }
        if !defs.is_empty() {
            schema.insert(key.to_owned(), JsonValue::Object(defs));
        }
    }
}

// JSON: the enum values of a `$ref` target, when that definition is an enum
fn ref_enum(property: &Map<String, JsonValue>, defs: &Map<String, JsonValue>) -> Option<JsonValue> {
    let name = property.get("$ref")?.as_str()?.rsplit('/').next()?;
    defs.get(name)?.get("enum").cloned()
}

// JSON: narrows one schemars property schema to what a caller needs
fn slim(property: &mut JsonValue, defs: &Map<String, JsonValue>) {
    let JsonValue::Object(map) = property else {
        return;
    };
    map.remove("default");
    map.remove("format");
    if let Some(JsonValue::Array(options)) = map.get("anyOf") {
        let concrete: Vec<JsonValue> = options
            .iter()
            .filter(|option| option.get("type").and_then(JsonValue::as_str) != Some("null"))
            .cloned()
            .collect();
        if let [single] = concrete.as_slice()
            && let JsonValue::Object(inner) = single.clone()
        {
            map.remove("anyOf");
            map.extend(inner);
        }
    }
    if let Some(JsonValue::Array(types)) =
        map.get("type").filter(|_| !map.contains_key("description"))
    {
        let concrete: Vec<JsonValue> = types.iter().filter(|t| *t != "null").cloned().collect();
        if let [single] = concrete.as_slice() {
            map.insert("type".to_owned(), single.clone());
        }
    }
    if let Some(values) = ref_enum(map, defs) {
        map.remove("$ref");
        map.insert("enum".to_owned(), values);
    }
    if let Some(JsonValue::Object(properties)) = map.get_mut("properties") {
        slim_properties(properties, defs);
    }
}

// JSON: slims each property, and leaves an id's `string` type implied
fn slim_properties(properties: &mut Map<String, JsonValue>, defs: &Map<String, JsonValue>) {
    for (name, property) in properties.iter_mut() {
        slim(property, defs);
        let is_id = name.ends_with("_id") || name.ends_with("_revision");
        if let JsonValue::Object(map) = property
            && is_id
            && map.len() == 1
            && map.get("type").and_then(JsonValue::as_str) == Some("string")
        {
            map.clear();
        }
    }
}

// JSON: schemars output in, compacted schemars output out
fn compact_input(schema: &Map<String, JsonValue>) -> Map<String, JsonValue> {
    let mut schema = schema.clone();
    schema.remove("$schema");
    schema.remove("title");
    let defs = match schema.get_mut("$defs") {
        Some(JsonValue::Object(defs)) => {
            let snapshot = defs.clone();
            defs.values_mut().for_each(|def| slim(def, &snapshot));
            defs.clone()
        },
        _ => Map::new(),
    };
    if let Some(JsonValue::Object(properties)) = schema.get_mut("properties") {
        slim_properties(properties, &defs);
        if properties.contains_key("ops") {
            properties.insert("ops".to_owned(), ops_schema());
        }
    }
    prune_definitions(&mut schema);
    schema
}

fn plain_ops(mut tool: Tool) -> Tool {
    let mut schema = (*tool.input_schema).clone();
    if let Some(JsonValue::Object(properties)) = schema.get_mut("properties")
        && properties.contains_key("ops")
    {
        properties.insert("ops".to_owned(), json!({ "type": "array" }));
    }
    tool.input_schema = Arc::new(schema);
    tool
}

fn compact(mut tool: Tool) -> Tool {
    tool.input_schema = Arc::new(compact_input(&tool.input_schema));
    tool.output_schema = None;
    tool.meta = None;
    tool
}

pub(super) fn tool_list(tools: &DocumentsMcpTools) -> Vec<Tool> {
    let server = tools.server_name();
    let tools_list = vec![
        compact(ListHandler { tools }.tool_definition(server)),
        compact(SearchHandler { tools }.tool_definition(server)),
        plain_ops(compact(CreateHandler { tools }.tool_definition(server))),
        compact(ReadHandler { tools }.tool_definition(server)),
        compact(EditHandler { tools }.tool_definition(server)),
        compact(CommentHandler { tools }.tool_definition(server)),
        compact(HistoryHandler { tools }.tool_definition(server)),
        compact(ProposalsHandler { tools }.tool_definition(server)),
        compact(ShareHandler { tools }.tool_definition(server)),
        compact(AccessHandler { tools }.tool_definition(server)),
        compact(CopyHandler { tools }.tool_definition(server)),
        compact(UpdateHandler { tools }.tool_definition(server)),
        compact(FolderHandler { tools }.tool_definition(server)),
        compact(TrashHandler { tools }.tool_definition(server)),
        compact(UntrashHandler { tools }.tool_definition(server)),
        compact(ExportHandler { tools, hop: None }.tool_definition(server)),
        compact(UploadHandler { tools, hop: None }.tool_definition(server)),
        compact(ImportHandler { tools }.tool_definition(server)),
        compact(GuideHandler { tools }.tool_definition(server)),
        compact(PeopleHandler { tools }.tool_definition(server)),
        compact(SubjectsHandler { tools }.tool_definition(server)),
    ];
    #[cfg(feature = "notifications")]
    let tools_list = {
        let mut tools_list = tools_list;
        tools_list.push(compact(InboxHandler { tools }.tool_definition(server)));
        tools_list
    };
    tools_list
}
