//! The text a model reads from a hosted tool's result, and the structured
//! content beside it, inside one byte budget per result.
//!
//! A tool answers with a typed output and a one-line summary. A model reads
//! only text content, so the text block is the summary followed by the output
//! rendered compactly ([`model_text`]): compact JSON with null fields, empty
//! strings and empty arrays and objects left out. A client that also takes
//! `structuredContent` receives the data twice, so the result's budget
//! ([`MODEL_TEXT_BUDGET`] by default, set per tool by
//! `McpToolHandler::model_text_budget`) is split between the two
//! ([`fit_result`]): the structured content is fitted to its half without
//! leaving its schema (trailing array items dropped, then the longest strings
//! shortened), and the text is rendered from what was kept. Sizes are counted
//! as the text travels, JSON-escaped. A rendering over its budget drops
//! trailing items of its largest arrays first, and cuts the text only when no
//! array is left to shorten; it then ends with a sentence naming what was left
//! out. When the output renders anything, the summary keeps only its first
//! line. A budget of zero appends nothing and fits nothing: the summary
//! carries all.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::{Map, Value as JsonValue};

pub const MODEL_TEXT_BUDGET: usize = 10 * 1024;

const SUMMARY_LIMIT: usize = 240;

const SHORTEST_CUT_STRING: usize = 64;

const NARROW: &str = "narrow the request with a filter or a limit, or fetch one record by id.";

#[derive(Debug, Clone)]
enum Step {
    Key(String),
    Index(usize),
}

/// A tool result fitted to its budget: the text block and the structured
/// content.
#[derive(Debug, Clone, PartialEq)]
pub struct FittedResult {
    pub text: String,
    // JSON: MCP `structuredContent`, still shaped by the tool's output schema.
    pub structured: JsonValue,
}

/// Fits a result for a client that takes `structuredContent`: each of the
/// structured content and the text gets half of `budget`. `text_body`, when
/// given, is the text in place of the rendered output, cut at a line.
// JSON: a tool's structured output.
#[must_use]
pub fn fit_result(
    summary: &str,
    output: &JsonValue,
    text_body: Option<&str>,
    budget: usize,
) -> FittedResult {
    if budget == 0 {
        return FittedResult {
            text: summary.to_owned(),
            structured: output.clone(),
        };
    }
    let half = budget / 2;
    let mut structured = output.clone();
    let (dropped, cut_bytes) = fit_value(&mut structured, half);
    let text = match text_body {
        Some(body) => body_text(summary, body, half),
        None => render(summary, &structured, half, dropped, cut_bytes),
    };
    FittedResult { text, structured }
}

// JSON: a tool's structured output, rendered for a model.
#[must_use]
pub fn model_text(summary: &str, output: &JsonValue, budget: usize) -> String {
    if budget == 0 {
        return summary.to_owned();
    }
    render(summary, output, budget, 0, 0)
}

/// A text body after its summary, cut at a line to fit `budget`.
#[must_use]
pub fn body_text(summary: &str, body: &str, budget: usize) -> String {
    let full = format!("{summary}\n\n{body}");
    if budget == 0 || wire_len(&full) <= budget {
        return full;
    }
    let head = format!("{}\n\n", first_line(summary));
    let room = budget.saturating_sub(wire_len(&head) + NOTE_ROOM);
    let mut kept = cut(body, room);
    if let Some(line_end) = kept.rfind('\n') {
        kept = &kept[..line_end];
    }
    let left = body.len() - kept.len();
    format!(
        "{head}{kept}\n[{left} more bytes of this text not shown; ask for a narrower part of it.]"
    )
}

const NOTE_ROOM: usize = 120;

// JSON: a tool's structured output, rendered for a model.
fn render(
    summary: &str,
    output: &JsonValue,
    budget: usize,
    already_dropped: usize,
    already_cut: usize,
) -> String {
    let Some(mut pruned) = prune(output) else {
        return cut(summary, budget).to_owned();
    };
    let summary = first_line(summary);
    let room = budget.saturating_sub(wire_len(summary) + 1);
    let mut dropped = already_dropped;
    let mut rendered = pruned.to_string();
    while wire_len(&rendered) > room {
        let Some(path) = largest_array(&pruned) else {
            break;
        };
        let kept = fitting_length(&mut pruned, &path, room);
        dropped += truncate_at(&mut pruned, &path, kept, true);
        rendered = pruned.to_string();
    }
    let shown = cut(&rendered, room);
    let cut_bytes = already_cut + rendered.len() - shown.len();
    let mut text = format!("{summary}\n{shown}");
    match (dropped, cut_bytes) {
        (0, 0) => {},
        (items, 0) => text.push_str(&format!("\n[{items} more items not shown; {NARROW}]")),
        (0, bytes) => text.push_str(&format!("\n[{bytes} more bytes not shown; {NARROW}]")),
        (items, bytes) => text.push_str(&format!(
            "\n[{items} more items and {bytes} more bytes not shown; {NARROW}]"
        )),
    }
    text
}

// JSON: fits a structured output to `budget` without leaving its schema:
// trailing items of its largest arrays go first, then its longest strings
// are shortened. Answers the items dropped and the bytes cut.
fn fit_value(value: &mut JsonValue, budget: usize) -> (usize, usize) {
    let mut dropped = trim_arrays(value, budget, true);
    let mut cut_bytes = 0usize;
    loop {
        let over = value.to_string().len().saturating_sub(budget);
        if over == 0 {
            break;
        }
        let Some(path) = longest_string(value) else {
            break;
        };
        let Some(JsonValue::String(text)) = at_mut(value, &path) else {
            break;
        };
        let keep = text.len().saturating_sub(over + 3);
        let shortened = format!("{}…", cut(text, keep));
        cut_bytes += text.len().saturating_sub(shortened.len());
        *text = shortened;
    }
    dropped += trim_arrays(value, budget, false);
    (dropped, cut_bytes)
}

// JSON: trailing items leave the largest array until the output fits. With
// `spare_outweighed`, an array smaller than the longest string is left for the
// string to be shortened first.
fn trim_arrays(value: &mut JsonValue, budget: usize, spare_outweighed: bool) -> usize {
    let mut dropped = 0usize;
    while value.to_string().len() > budget {
        let Some(path) = largest_array(value) else {
            break;
        };
        if spare_outweighed && outweighed(value, &path) {
            break;
        }
        let kept = fitting_length(value, &path, budget);
        let removed = truncate_at(value, &path, kept, false);
        if removed == 0 {
            break;
        }
        dropped += removed;
    }
    dropped
}

// JSON: whether the longest string of an output is larger than the array at
// `path`.
fn outweighed(value: &mut JsonValue, path: &[Step]) -> bool {
    let array = at_mut(value, path).map_or(0, |found| found.to_string().len());
    let Some(longest) = longest_string(value) else {
        return false;
    };
    match at_mut(value, &longest) {
        Some(JsonValue::String(text)) => text.len() > array,
        _ => false,
    }
}

// JSON: the path to the longest string still worth shortening.
fn longest_string(value: &JsonValue) -> Option<Vec<Step>> {
    let mut best: Option<(usize, Vec<Step>)> = None;
    strings(value, &mut Vec::new(), &mut best);
    best.map(|(_, path)| path)
}

// JSON: every string of a structured output longer than the shortest one cut.
fn strings(value: &JsonValue, path: &mut Vec<Step>, best: &mut Option<(usize, Vec<Step>)>) {
    match value {
        JsonValue::String(text) => {
            if text.len() > SHORTEST_CUT_STRING
                && best.as_ref().is_none_or(|(len, _)| text.len() > *len)
            {
                *best = Some((text.len(), path.clone()));
            }
        },
        JsonValue::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                path.push(Step::Index(index));
                strings(item, path, best);
                path.pop();
            }
        },
        JsonValue::Object(fields) => {
            for (key, field) in fields {
                path.push(Step::Key(key.clone()));
                strings(field, path, best);
                path.pop();
            }
        },
        _ => {},
    }
}

fn first_line(summary: &str) -> &str {
    let line = summary.lines().next().unwrap_or_default();
    cut(line, SUMMARY_LIMIT)
}

fn wire_len(text: &str) -> usize {
    serde_json::to_string(text).map_or(text.len(), |escaped| escaped.len() - 2)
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
        if wire_len(&root.to_string()) <= budget {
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
fn truncate_at(root: &mut JsonValue, path: &[Step], kept: usize, prune_emptied: bool) -> usize {
    let Some(JsonValue::Array(items)) = at_mut(root, path) else {
        return 0;
    };
    let dropped = items.len().saturating_sub(kept);
    items.truncate(kept);
    let emptied = items.is_empty();
    if emptied && prune_emptied {
        *root = prune(root).unwrap_or(JsonValue::Null);
    }
    dropped
}

fn cut(text: &str, budget: usize) -> &str {
    if wire_len(text) <= budget {
        return text;
    }
    let mut end = budget.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    while end > 0 && wire_len(&text[..end]) > budget {
        end -= 1;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
    }
    &text[..end]
}
