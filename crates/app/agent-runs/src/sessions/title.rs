//! The title a session takes from its first prompt until its owner names it.
//!
//! The title is the prompt's first line that carries words, with its
//! whitespace collapsed and cut near [`OPENING_TITLE_LEN`] characters. Leading
//! lines that are wholly one bracketed marker (`[...]`) are skipped: a client
//! may prefix the prompt with a line that tells the agent where it was asked
//! from, which is not what the person asked. A prompt with no such line has
//! no title, and the list keeps naming the session after its context or agent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const OPENING_TITLE_LEN: usize = 60;

const ELLIPSIS: char = '\u{2026}';

fn is_marker(line: &str) -> bool {
    line.len() >= 2 && line.starts_with('[') && line.ends_with(']')
}

#[must_use]
pub fn opening_title(prompt: &str) -> Option<String> {
    let line = prompt
        .lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty() || is_marker(line))
        .find(|line| !line.is_empty())?;
    let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= OPENING_TITLE_LEN {
        return Some(collapsed);
    }
    let cut: String = collapsed.chars().take(OPENING_TITLE_LEN).collect();
    let floor = OPENING_TITLE_LEN / 2;
    let kept = match cut.rsplit_once(' ') {
        Some((head, _rest)) if head.chars().count() >= floor => head,
        Some(_) | None => cut.as_str(),
    };
    let mut title = kept.trim_end().to_owned();
    title.push(ELLIPSIS);
    Some(title)
}
