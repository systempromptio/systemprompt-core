//! The label a person sees for a server tool: the title the server declares
//! for it (its own `title`, then `annotations.title`), else its name made
//! readable, `list_users` read as `List users`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::mcp::types::ToolInfo;

#[must_use]
pub fn tool_title(tool: &ToolInfo) -> String {
    let declared = tool
        .title
        .as_deref()
        .or_else(|| tool.annotations.as_ref()?.title.as_deref())
        .map(shown)
        .filter(|title| !title.is_empty());
    declared.unwrap_or_else(|| humanize_tool_name(&tool.name))
}

const TITLE_MAX_CHARS: usize = 80;

// Why: MCP servers are untrusted and this is the one label a person reads,
// so a declared title is cut to its first line, stripped of control
// characters and capped.
fn shown(declared: &str) -> String {
    declared
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(TITLE_MAX_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[must_use]
pub fn humanize_tool_name(name: &str) -> String {
    let words = split_words(name);
    if words.is_empty() {
        return name.trim().to_owned();
    }
    let mut out = String::with_capacity(name.len());
    for (index, word) in words.iter().enumerate() {
        if index == 0 {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
                out.push_str(chars.as_str());
            }
        } else {
            out.push(' ');
            out.push_str(word);
        }
    }
    out
}

fn split_words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            flush(&mut current, &mut words);
            previous_lower = false;
            continue;
        }
        if c.is_uppercase() && previous_lower {
            flush(&mut current, &mut words);
        }
        previous_lower = c.is_lowercase() || c.is_ascii_digit();
        current.push(c);
    }
    flush(&mut current, &mut words);
    words
        .into_iter()
        .map(|word| {
            let acronym = word.chars().count() > 1 && word.chars().all(|c| !c.is_lowercase());
            if acronym { word } else { word.to_lowercase() }
        })
        .collect()
}

fn flush(current: &mut String, words: &mut Vec<String>) {
    if !current.is_empty() {
        words.push(std::mem::take(current));
    }
}
