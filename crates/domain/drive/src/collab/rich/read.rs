//! Reading the root list `blocks` into a [`LiveDocument`] (`model.js`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{LoroMap, LoroMovableList, LoroText, LoroValue, TextDelta};

use super::kind::read_kind;
use super::model::{LiveBlock, LiveBlockKind, LiveDocument, LiveMarks, LiveRun};
use super::table::read_table;
use crate::collab::LiveReplica;
use crate::collab::access::{id_of, list_of, map_at, string_of, text_of};

pub(in crate::collab) const BLOCKS: &str = "blocks";

impl LiveReplica {
    #[must_use]
    pub fn read_document(&self) -> LiveDocument {
        LiveDocument {
            blocks: read_blocks(&self.doc().get_movable_list(BLOCKS), false),
        }
    }

    #[must_use]
    pub fn read_block(&self, id: &systemprompt_identifiers::DocumentNodeId) -> Option<LiveBlock> {
        let located = self.locate(id)?;
        read_block(&located.map, located.in_cell)
    }
}

pub(crate) fn read_blocks(list: &LoroMovableList, in_cell: bool) -> Vec<LiveBlock> {
    (0..list.len())
        .filter_map(|at| map_at(list, at))
        .filter_map(|map| read_block(&map, in_cell))
        .collect()
}

pub(crate) fn read_block(map: &LoroMap, in_cell: bool) -> Option<LiveBlock> {
    let id = id_of(map)?;
    if !in_cell && list_of(map, "rows").is_some() {
        if let Some(table) = read_table(map) {
            return Some(LiveBlock {
                id,
                kind: LiveBlockKind::Table,
                runs: Vec::new(),
                table: Some(table),
            });
        }
    }
    let kind = read_kind(&string_of(map, "kind").unwrap_or_default());
    let runs = text_of(map).map_or_else(Vec::new, |text| match kind {
        LiveBlockKind::Code { .. } => plain_runs(&text),
        _ => read_runs(&text),
    });
    Some(LiveBlock {
        id,
        kind,
        runs,
        table: None,
    })
}

fn plain_runs(text: &LoroText) -> Vec<LiveRun> {
    let text = text.to_string();
    if text.is_empty() {
        return Vec::new();
    }
    vec![LiveRun {
        text,
        marks: LiveMarks::default(),
    }]
}

pub(super) fn read_runs(text: &LoroText) -> Vec<LiveRun> {
    let mut runs: Vec<LiveRun> = Vec::new();
    for delta in text.to_delta() {
        let TextDelta::Insert { insert, attributes } = delta else {
            continue;
        };
        if insert.is_empty() {
            continue;
        }
        let mut marks = LiveMarks::default();
        for (key, value) in attributes.iter().flatten() {
            apply_mark(&mut marks, key, value);
        }
        match runs.last_mut() {
            Some(last) if last.marks == marks => last.text.push_str(&insert),
            _ => runs.push(LiveRun {
                text: insert,
                marks,
            }),
        }
    }
    runs
}

fn apply_mark(marks: &mut LiveMarks, key: &str, value: &LoroValue) {
    let flag = !matches!(value, LoroValue::Null | LoroValue::Bool(false));
    let text = match value {
        LoroValue::String(text) => Some(text.to_string()),
        LoroValue::Null | LoroValue::Bool(false) => None,
        other => Some(format!("{other:?}")),
    };
    match key {
        "bold" => marks.bold = flag,
        "italic" => marks.italic = flag,
        "underline" => marks.underline = flag,
        "strike" => marks.strike = flag,
        "code" => marks.code = flag,
        "link" => marks.link = text,
        "color" => marks.color = text,
        "highlight" => marks.highlight = text,
        "comment" => marks.comment = text,
        _ => {},
    }
}
