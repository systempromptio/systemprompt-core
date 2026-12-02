//! Block writes: insert, split, join with the block before, change kind,
//! indent a list item and remove a block.
//!
//! A split keeps the kind except that a heading split at its end continues
//! as a paragraph, as the web editor's `splitBlock` does. Opaque blocks are
//! never removed here (`ids.js` `keepOpaquePlugin`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{LoroText, LoroValue};
use systemprompt_identifiers::DocumentNodeId;

use super::kind::{kind_json, read_kind};
use super::model::{LiveBlockKind, LiveMarkKey, LiveRun};
use super::read::{BLOCKS, read_runs};
use crate::collab::access::{map_at, string_of};
use crate::collab::{LiveModelError, LiveReplica};

const LIST_LEVEL_MAX: i16 = 9;

impl LiveReplica {
    pub fn insert_block(
        &mut self,
        after: Option<&DocumentNodeId>,
        kind: &LiveBlockKind,
    ) -> Result<DocumentNodeId, LiveModelError> {
        if !kind.holds_text() && !matches!(kind, LiveBlockKind::Divider | LiveBlockKind::PageBreak)
        {
            return Err(LiveModelError::WrongKind);
        }
        let (list, at) = match after {
            Some(after) => {
                let located = self
                    .locate(after)
                    .ok_or_else(|| LiveModelError::Unknown { id: after.clone() })?;
                (located.list, located.at + 1)
            },
            None => (self.doc().get_movable_list(BLOCKS), 0),
        };
        let (id, map) = self.new_entry(&list, at)?;
        map.insert("kind", kind_json(kind)?)?;
        map.insert_container("text", LoroText::new())?;
        Ok(id)
    }

    pub fn split_block(
        &mut self,
        block: &DocumentNodeId,
        at: usize,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let (located, text) = self.text_block(block)?;
        let len = text.len_unicode();
        if at > len {
            return Err(LiveModelError::Range {
                id: block.clone(),
                at,
                len,
            });
        }
        let kind = read_kind(&string_of(&located.map, "kind").unwrap_or_default());
        let next = match kind {
            LiveBlockKind::Heading { .. } if at == len => LiveBlockKind::Paragraph,
            other => other,
        };
        let tail = tail_runs(read_runs(&text), at);
        let (id, map) = self.new_entry(&located.list, located.at + 1)?;
        map.insert("kind", kind_json(&next)?)?;
        let fresh = map.insert_container("text", LoroText::new())?;
        write_runs(&fresh, 0, &tail)?;
        if at < len {
            text.delete(at, len - at)?;
        }
        Ok(id)
    }

    pub fn join_with_previous(
        &mut self,
        block: &DocumentNodeId,
    ) -> Result<(DocumentNodeId, usize), LiveModelError> {
        let (located, text) = self.text_block(block)?;
        let no_previous = || LiveModelError::NoPrevious { id: block.clone() };
        let previous = located
            .at
            .checked_sub(1)
            .and_then(|at| map_at(&located.list, at))
            .ok_or_else(no_previous)?;
        let previous_id = crate::collab::access::id_of(&previous).ok_or_else(no_previous)?;
        let (_, target) = self
            .text_block(&previous_id)
            .map_err(|_not_text| no_previous())?;
        let offset = target.len_unicode();
        write_runs(&target, offset, &read_runs(&text))?;
        located.list.delete(located.at, 1)?;
        Ok((previous_id, offset))
    }

    pub fn set_block_kind(
        &mut self,
        block: &DocumentNodeId,
        kind: &LiveBlockKind,
    ) -> Result<(), LiveModelError> {
        if !kind.holds_text() {
            return Err(LiveModelError::WrongKind);
        }
        let (located, _) = self.text_block(block)?;
        let json = kind_json(kind)?;
        if string_of(&located.map, "kind").as_deref() != Some(json.as_str()) {
            located.map.insert("kind", json)?;
        }
        Ok(())
    }

    pub fn indent_list(&mut self, block: &DocumentNodeId, by: i8) -> Result<u8, LiveModelError> {
        let (located, _) = self.text_block(block)?;
        let LiveBlockKind::ListItem {
            level,
            ordered,
            checked,
        } = read_kind(&string_of(&located.map, "kind").unwrap_or_default())
        else {
            return Err(LiveModelError::NotList { id: block.clone() });
        };
        let level = (i16::from(level) + i16::from(by)).clamp(1, LIST_LEVEL_MAX) as u8;
        let kind = LiveBlockKind::ListItem {
            level,
            ordered,
            checked,
        };
        located.map.insert("kind", kind_json(&kind)?)?;
        Ok(level)
    }

    pub fn delete_block(&mut self, block: &DocumentNodeId) -> Result<(), LiveModelError> {
        let located = self
            .locate(block)
            .ok_or_else(|| LiveModelError::Unknown { id: block.clone() })?;
        let kind = read_kind(&string_of(&located.map, "kind").unwrap_or_default());
        if matches!(kind, LiveBlockKind::Opaque(_)) {
            return Err(LiveModelError::Opaque { id: block.clone() });
        }
        located.list.delete(located.at, 1)?;
        Ok(())
    }
}

fn tail_runs(runs: Vec<LiveRun>, at: usize) -> Vec<LiveRun> {
    let mut start = 0;
    let mut out = Vec::new();
    for run in runs {
        let len = run.text.chars().count();
        if start + len > at {
            let skip = at.saturating_sub(start);
            out.push(LiveRun {
                text: run.text.chars().skip(skip).collect(),
                marks: run.marks,
            });
        }
        start += len;
    }
    out
}

pub(super) fn write_runs(
    text: &LoroText,
    at: usize,
    runs: &[LiveRun],
) -> Result<(), LiveModelError> {
    let mut pos = at;
    for run in runs {
        let len = run.text.chars().count();
        if len == 0 {
            continue;
        }
        text.insert(pos, &run.text)?;
        let range = pos..pos + len;
        for key in LiveMarkKey::ALL {
            match run_value(run, key) {
                Some(value) => text.mark(range.clone(), key.key(), value)?,
                None => text.unmark(range.clone(), key.key())?,
            }
        }
        pos += len;
    }
    Ok(())
}

fn run_value(run: &LiveRun, key: LiveMarkKey) -> Option<LoroValue> {
    let marks = &run.marks;
    let flag = |on: bool| on.then_some(LoroValue::Bool(true));
    let valued = |value: &Option<String>| value.as_deref().map(LoroValue::from);
    match key {
        LiveMarkKey::Bold => flag(marks.bold),
        LiveMarkKey::Italic => flag(marks.italic),
        LiveMarkKey::Underline => flag(marks.underline),
        LiveMarkKey::Strike => flag(marks.strike),
        LiveMarkKey::Code => flag(marks.code),
        LiveMarkKey::Link => valued(&marks.link),
        LiveMarkKey::Color => valued(&marks.color),
        LiveMarkKey::Highlight => valued(&marks.highlight),
        LiveMarkKey::Comment => valued(&marks.comment),
    }
}
