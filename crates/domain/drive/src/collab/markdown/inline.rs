//! Inline runs written as Markdown, as core's model writer renders marks.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::collab::rich::{LiveMarks, LiveRun};

pub(super) fn render(runs: &[LiveRun]) -> String {
    let mut out = String::new();
    for (text, marks) in written_runs(runs) {
        let mut piece = if marks.code {
            format!("`{text}`")
        } else {
            escape(&text)
        };
        if marks.underline {
            piece = format!("<u>{piece}</u>");
        }
        for (held, fence) in [
            (marks.strike, "~~"),
            (marks.italic, "*"),
            (marks.bold, "**"),
        ] {
            if held {
                piece = format!("{fence}{piece}{fence}");
            }
        }
        if let Some(href) = &marks.link {
            piece = format!("[{piece}]({href})");
        }
        out.push_str(&piece);
    }
    out
}

fn written_runs(runs: &[LiveRun]) -> Vec<(String, LiveMarks)> {
    let mut out: Vec<(String, LiveMarks)> = Vec::new();
    for run in runs.iter().filter(|run| !run.text.is_empty()) {
        let marks = LiveMarks {
            color: None,
            highlight: None,
            ..run.marks.clone()
        };
        match out.last_mut() {
            Some((text, last)) if *last == marks => text.push_str(&run.text),
            _ => out.push((run.text.clone(), marks)),
        }
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
