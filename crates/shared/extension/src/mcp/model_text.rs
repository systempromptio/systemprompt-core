//! The text a model reads from a hosted tool's result.
//!
//! A tool answers with a typed output (sent whole as `structuredContent`) and
//! a one-line summary. A model reads only text content, so the text block is
//! the summary followed by the output rendered compactly ([`model_text`]):
//! compact JSON with null fields, empty strings and empty arrays and objects
//! left out, inside a byte budget ([`MODEL_TEXT_BUDGET`] by default, set per
//! tool by `McpToolHandler::model_text_budget`). A rendering over the budget
//! drops trailing items of its largest arrays first, and cuts the text only
//! when no array is left to shorten; it then ends with a sentence naming what
//! was left out. A budget of zero appends nothing: the summary carries all.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::{Map, Value as JsonValue};

pub const MODEL_TEXT_BUDGET: usize = 8 * 1024;

#[derive(Debug, Clone)]
enum Step {
    Key(String),
    Index(usize),
}

// JSON: a tool's structured output, rendered for a model.
#[must_use]
pub fn model_text(summary: &str, output: &JsonValue, budget: usize) -> String {
    if budget == 0 {
        return summary.to_owned();
    }
    let Some(mut pruned) = prune(output) else {
        return summary.to_owned();
    };
    let mut dropped = 0usize;
    let mut rendered = pruned.to_string();
    while rendered.len() > budget {
        let Some(path) = largest_array(&pruned) else {
            break;
        };
        let kept = fitting_length(&mut pruned, &path, budget);
        dropped += truncate_at(&mut pruned, &path, kept);
        rendered = pruned.to_string();
    }
    let mut text = format!("{summary}\n{}", cut(&rendered, budget));
    let cut_bytes = rendered.len().saturating_sub(budget);
    match (dropped, cut_bytes) {
        (0, 0) => {},
        (items, 0) => text.push_str(&format!(
            "\n[{items} more items not shown; narrow the request with a filter or a limit, or fetch one record by id.]"
        )),
        (_, bytes) => text.push_str(&format!(
            "\n[{bytes} more bytes not shown; narrow the request with a filter or a limit, or fetch one record by id.]"
        )),
    }
    text
}

// JSON: the output with null fields, empty strings and empty containers
// dropped.
fn prune(value: &JsonValue) -> Option<JsonValue> {
    match value {
        JsonValue::Null => None,
        JsonValue::String(text) if text.is_empty() => None,
        JsonValue::Array(items) => {
            let kept: Vec<JsonValue> = items.iter().filter_map(prune).collect();
            (!kept.is_empty()).then_some(JsonValue::Array(kept))
        },
        JsonValue::Object(fields) => {
            let kept: Map<String, JsonValue> = fields
                .iter()
                .filter_map(|(key, field)| prune(field).map(|field| (key.clone(), field)))
                .collect();
            (!kept.is_empty()).then_some(JsonValue::Object(kept))
        },
        other => Some(other.clone()),
    }
}

// JSON: the path to the longest array (by its rendered length) still holding
// items.
fn largest_array(value: &JsonValue) -> Option<Vec<Step>> {
    let mut found = Vec::new();
    arrays(value, &mut Vec::new(), &mut found);
    found
        .into_iter()
        .max_by_key(|(size, _)| *size)
        .map(|(_, path)| path)
}

// JSON: every non-empty array of a structured output, with its rendered length.
fn arrays(value: &JsonValue, path: &mut Vec<Step>, found: &mut Vec<(usize, Vec<Step>)>) {
    match value {
        JsonValue::Array(items) => {
            if !items.is_empty() {
                found.push((value.to_string().len(), path.clone()));
            }
            for (index, item) in items.iter().enumerate() {
                path.push(Step::Index(index));
                arrays(item, path, found);
                path.pop();
            }
        },
        JsonValue::Object(fields) => {
            for (key, field) in fields {
                path.push(Step::Key(key.clone()));
                arrays(field, path, found);
                path.pop();
            }
        },
        _ => {},
    }
}

// JSON: the value a path names inside a structured output.
fn at<'a>(value: &'a JsonValue, path: &[Step]) -> Option<&'a JsonValue> {
    path.iter().try_fold(value, |current, step| match step {
        Step::Key(key) => current.get(key),
        Step::Index(index) => current.get(index),
    })
}

// JSON: the value a path names inside a structured output, for truncation.
fn at_mut<'a>(value: &'a mut JsonValue, path: &[Step]) -> Option<&'a mut JsonValue> {
    path.iter().try_fold(value, |current, step| match step {
        Step::Key(key) => current.get_mut(key),
        Step::Index(index) => current.get_mut(*index),
    })
}

// JSON: the most items of the array at `path` that keep the rendering in
// budget.
fn fitting_length(root: &mut JsonValue, path: &[Step], budget: usize) -> usize {
    let Some(JsonValue::Array(items)) = at(root, path) else {
        return 0;
    };
    let full = items.clone();
    let (mut low, mut high) = (0usize, full.len().saturating_sub(1));
    while low < high {
        let middle = (low + high).div_ceil(2);
        if let Some(JsonValue::Array(items)) = at_mut(root, path) {
            *items = full[..middle].to_vec();
        }
        if root.to_string().len() <= budget {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    if let Some(JsonValue::Array(items)) = at_mut(root, path) {
        *items = full;
    }
    low
}

// JSON: shortens the array at `path` to `kept` items, answering how many went.
fn truncate_at(root: &mut JsonValue, path: &[Step], kept: usize) -> usize {
    let Some(JsonValue::Array(items)) = at_mut(root, path) else {
        return 0;
    };
    let dropped = items.len().saturating_sub(kept);
    items.truncate(kept);
    let emptied = items.is_empty();
    if emptied {
        *root = prune(root).unwrap_or(JsonValue::Null);
    }
    dropped
}

fn cut(text: &str, budget: usize) -> &str {
    if text.len() <= budget {
        return text;
    }
    let mut end = budget;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
