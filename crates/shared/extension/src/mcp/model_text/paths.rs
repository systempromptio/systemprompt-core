//! Paths into a structured output: finding its longest strings and largest
//! arrays, and shortening an array in place.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value as JsonValue;

use super::{SHORTEST_CUT_STRING, Step, prune, wire_len};

// JSON: whether the longest string of an output is larger than the array at
// `path`.
pub(super) fn outweighed(value: &mut JsonValue, path: &[Step]) -> bool {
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
pub(super) fn longest_string(value: &JsonValue) -> Option<Vec<Step>> {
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

// JSON: the path to the longest array (by its rendered length) still holding
// items.
pub(super) fn largest_array(value: &JsonValue) -> Option<Vec<Step>> {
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
pub(super) fn at_mut<'a>(value: &'a mut JsonValue, path: &[Step]) -> Option<&'a mut JsonValue> {
    path.iter().try_fold(value, |current, step| match step {
        Step::Key(key) => current.get_mut(key),
        Step::Index(index) => current.get_mut(*index),
    })
}

// JSON: the most items of the array at `path` that keep the rendering in
// budget.
pub(super) fn fitting_length(root: &mut JsonValue, path: &[Step], budget: usize) -> usize {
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
pub(super) fn truncate_at(
    root: &mut JsonValue,
    path: &[Step],
    kept: usize,
    prune_emptied: bool,
) -> usize {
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
