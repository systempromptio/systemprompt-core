//! Snippets and highlights: the window of a passage that shows why it matched.
//!
//! The query is split into terms (lower-cased words of two characters or more).
//! The window opens a little before the first term the passage contains and
//! holds at most [`SNIPPET_CHARS`] characters; without a term it is the head of
//! the passage. Highlights are character offsets into the window, so a client
//! marks them without searching again, and the cut flags say where to draw an
//! ellipsis.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

pub const SNIPPET_CHARS: usize = 240;
pub const LEAD_CHARS: usize = 60;

/// A marked run of a snippet, in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Highlight {
    pub start: usize,
    pub len: usize,
}

/// The window of a passage shown under a result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub text: String,
    pub highlights: Vec<Highlight>,
    pub cut_before: bool,
    pub cut_after: bool,
}

pub fn terms(query: &str) -> Vec<Vec<char>> {
    let mut out: Vec<Vec<char>> = Vec::new();
    for word in query.split(|c: char| !c.is_alphanumeric()) {
        let lowered: Vec<char> = word.chars().map(fold).collect();
        if lowered.len() >= 2 && !out.contains(&lowered) {
            out.push(lowered);
        }
    }
    out
}

pub fn snippet(content: &str, query: &str) -> Snippet {
    let chars: Vec<char> = content.chars().collect();
    let folded: Vec<char> = chars.iter().copied().map(fold).collect();
    let wanted = terms(query);
    let matches = find_all(&folded, &wanted);
    let start = matches
        .first()
        .map_or(0, |found| found.start.saturating_sub(LEAD_CHARS));
    let start = word_start(&chars, start);
    let end = (start + SNIPPET_CHARS).min(chars.len());
    let highlights = matches
        .iter()
        .filter(|found| found.start >= start && found.start + found.len <= end)
        .map(|found| Highlight {
            start: found.start - start,
            len: found.len,
        })
        .collect();
    Snippet {
        text: chars[start..end].iter().collect(),
        highlights,
        cut_before: start > 0,
        cut_after: end < chars.len(),
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find_all(folded: &[char], wanted: &[Vec<char>]) -> Vec<Highlight> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < folded.len() {
        let boundary = at == 0 || !folded[at - 1].is_alphanumeric();
        let hit = boundary
            .then(|| {
                wanted
                    .iter()
                    .filter(|term| folded[at..].starts_with(term))
                    .map(Vec::len)
                    .max()
            })
            .flatten();
        if let Some(len) = hit {
            found.push(Highlight { start: at, len });
            at += len;
        } else {
            at += 1;
        }
    }
    found
}

fn word_start(chars: &[char], from: usize) -> usize {
    let mut at = from;
    while at > 0 && at < chars.len() && chars[at - 1].is_alphanumeric() {
        at -= 1;
    }
    at
}
