//! Text writes inside one block: insert and delete text, set, clear and
//! toggle marks, and insert a mention token.
//!
//! Positions are Unicode scalar offsets, as core's engine counts them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ops::Range;

use loro::{LoroText, LoroValue};
use systemprompt_identifiers::DocumentNodeId;

use super::kind::read_kind;
use super::locate::LocatedBlock;
use super::model::{LiveMark, LiveMarkKey, LiveMarks, LiveMention};
use super::read::read_runs;
use crate::collab::access::{string_of, text_of};
use crate::collab::{LiveModelError, LiveReplica};

const MENTION_LABEL_MAX: usize = 120;

impl LiveReplica {
    pub fn insert_text(
        &mut self,
        block: &DocumentNodeId,
        at: usize,
        text: &str,
    ) -> Result<(), LiveModelError> {
        let (_, target) = self.text_block(block)?;
        check(block, &target, at..at)?;
        target.insert(at, text)?;
        Ok(())
    }

    pub fn delete_text(
        &mut self,
        block: &DocumentNodeId,
        range: Range<usize>,
    ) -> Result<(), LiveModelError> {
        let (_, target) = self.text_block(block)?;
        check(block, &target, range.clone())?;
        if !range.is_empty() {
            target.delete(range.start, range.len())?;
        }
        Ok(())
    }

    pub fn set_mark(
        &mut self,
        block: &DocumentNodeId,
        range: Range<usize>,
        mark: &LiveMark,
    ) -> Result<(), LiveModelError> {
        let (_, target) = self.text_block(block)?;
        check(block, &target, range.clone())?;
        if range.is_empty() {
            return Ok(());
        }
        let value = mark
            .value()
            .map_or(LoroValue::Bool(true), |value| LoroValue::from(value));
        target.mark(range, mark.key().key(), value)?;
        Ok(())
    }

    pub fn clear_mark(
        &mut self,
        block: &DocumentNodeId,
        range: Range<usize>,
        key: LiveMarkKey,
    ) -> Result<(), LiveModelError> {
        let (_, target) = self.text_block(block)?;
        check(block, &target, range.clone())?;
        if !range.is_empty() {
            target.unmark(range, key.key())?;
        }
        Ok(())
    }

    pub fn toggle_mark(
        &mut self,
        block: &DocumentNodeId,
        range: Range<usize>,
        mark: &LiveMark,
    ) -> Result<bool, LiveModelError> {
        let (_, target) = self.text_block(block)?;
        check(block, &target, range.clone())?;
        if covered(&target, &range, mark) {
            self.clear_mark(block, range, mark.key())?;
            return Ok(false);
        }
        self.set_mark(block, range, mark)?;
        Ok(true)
    }

    pub fn insert_mention(
        &mut self,
        block: &DocumentNodeId,
        at: usize,
        mention: &LiveMention,
    ) -> Result<usize, LiveModelError> {
        let token = mention_token(mention);
        self.insert_text(block, at, &token)?;
        Ok(token.chars().count())
    }

    pub(super) fn text_block(
        &self,
        block: &DocumentNodeId,
    ) -> Result<(LocatedBlock, LoroText), LiveModelError> {
        let located = self
            .locate(block)
            .ok_or_else(|| LiveModelError::Unknown { id: block.clone() })?;
        let kind = read_kind(&string_of(&located.map, "kind").unwrap_or_default());
        let text = text_of(&located.map)
            .filter(|_| kind.holds_text())
            .ok_or_else(|| LiveModelError::NotText { id: block.clone() })?;
        Ok((located, text))
    }
}

fn check(
    block: &DocumentNodeId,
    text: &LoroText,
    range: Range<usize>,
) -> Result<(), LiveModelError> {
    let len = text.len_unicode();
    if range.start > range.end || range.end > len {
        return Err(LiveModelError::Range {
            id: block.clone(),
            at: range.end.max(range.start),
            len,
        });
    }
    Ok(())
}

fn covered(text: &LoroText, range: &Range<usize>, mark: &LiveMark) -> bool {
    if range.is_empty() {
        return false;
    }
    let mut at = 0;
    for run in read_runs(text) {
        let end = at + run.text.chars().count();
        if end > range.start && at < range.end && !carries(&run.marks, mark) {
            return false;
        }
        at = end;
    }
    true
}

fn carries(marks: &LiveMarks, mark: &LiveMark) -> bool {
    match mark {
        LiveMark::Bold => marks.bold,
        LiveMark::Italic => marks.italic,
        LiveMark::Underline => marks.underline,
        LiveMark::Strike => marks.strike,
        LiveMark::Code => marks.code,
        LiveMark::Link(value) => marks.link.as_ref() == Some(value),
        LiveMark::Color(value) => marks.color.as_ref() == Some(value),
        LiveMark::Highlight(value) => marks.highlight.as_ref() == Some(value),
        LiveMark::Comment(value) => marks.comment.as_ref() == Some(value),
    }
}

pub(crate) fn mention_token(mention: &LiveMention) -> String {
    let cleaned: String = mention
        .label
        .chars()
        .map(|c| {
            if matches!(c, '[' | ']' | '(' | ')' | '\n') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let label: String = cleaned.trim().chars().take(MENTION_LABEL_MAX).collect();
    let label = label.trim();
    let label = if label.is_empty() {
        mention.user_id.as_str()
    } else {
        label
    };
    format!("@[{label}](user:{})", mention.user_id.as_str())
}
