//! A table block held as containers (`table-model.js`): read into a
//! [`LiveTable`], and its rows and columns inserted and removed.
//!
//! The table map keeps `props` (`columns` JSON text of widths in points,
//! `header_rows` an integer, `style` a string) and `rows`, a movable list of
//! `{id, cells}`; a cell is `{id, props, blocks}` with `colspan` and
//! `rowspan` left out at 1. Reading also takes the earlier spelling where
//! every value was JSON text. A table with no rows reads as opaque.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{LoroMap, LoroMovableList, LoroText};
use serde::Deserialize;
use systemprompt_identifiers::DocumentNodeId;

use super::kind::{TABLE_KIND, kind_json};
use super::model::{LiveBlockKind, LiveCell, LiveRow, LiveTable};
use super::read::{BLOCKS, read_blocks};
use crate::collab::access::{
    child_list, child_map, id_of, int_of, list_of, map_at, map_of, position, string_of,
};
use crate::collab::{LiveModelError, LiveReplica};

#[derive(Deserialize)]
struct ColumnRead {
    width: Option<f64>,
}

pub(super) fn read_table(map: &LoroMap) -> Option<LiveTable> {
    let props = map_of(map, "props");
    let list = list_of(map, "rows")?;
    let rows: Vec<LiveRow> = (0..list.len())
        .filter_map(|r| map_at(&list, r))
        .filter_map(|row| read_row(&row))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let columns = props
        .as_ref()
        .and_then(|props| string_of(props, "columns"))
        .and_then(|json| serde_json::from_str::<Vec<ColumnRead>>(&json).ok())
        .unwrap_or_default();
    Some(LiveTable {
        header_rows: props
            .as_ref()
            .and_then(|props| int_of(props, "header_rows"))
            .map_or(0, |n| n.max(0) as u32),
        style: props.as_ref().and_then(|props| string_of(props, "style")),
        columns_pt: columns
            .iter()
            .map(|column| column.width.filter(|w| *w > 0.0).map(|w| w.round() as u32))
            .collect(),
        rows,
    })
}

fn read_row(row: &LoroMap) -> Option<LiveRow> {
    let cells = list_of(row, "cells")?;
    Some(LiveRow {
        id: id_of(row)?,
        cells: (0..cells.len())
            .filter_map(|c| map_at(&cells, c))
            .filter_map(|cell| read_cell(&cell))
            .collect(),
    })
}

fn read_cell(cell: &LoroMap) -> Option<LiveCell> {
    let props = map_of(cell, "props");
    let text = |key| props.as_ref().and_then(|props| string_of(props, key));
    let span = |key| {
        props
            .as_ref()
            .and_then(|props| int_of(props, key))
            .map_or(1, |n| n.max(1) as u32)
    };
    Some(LiveCell {
        id: id_of(cell)?,
        colspan: span("colspan"),
        rowspan: span("rowspan"),
        shade: text("shade"),
        align: text("align"),
        valign: text("valign"),
        blocks: list_of(cell, "blocks").map_or_else(Vec::new, |blocks| read_blocks(&blocks, true)),
    })
}

impl LiveReplica {
    pub fn insert_table(
        &mut self,
        after: Option<&DocumentNodeId>,
        rows: usize,
        columns: usize,
    ) -> Result<DocumentNodeId, LiveModelError> {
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
        map.insert("kind", TABLE_KIND)?;
        map.insert_container("text", LoroText::new())?;
        child_map(&map, "props")?;
        let row_list = child_list(&map, "rows")?;
        for r in 0..rows.max(1) {
            self.new_row(&row_list, r, columns.max(1))?;
        }
        Ok(id)
    }

    pub fn insert_table_row(
        &mut self,
        table: &DocumentNodeId,
        at: usize,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let rows = self.table_rows(table)?;
        let columns = (0..rows.len())
            .filter_map(|r| map_at(&rows, r))
            .filter_map(|row| list_of(&row, "cells"))
            .map(|cells| cells.len())
            .max()
            .unwrap_or(1);
        self.new_row(&rows, at.min(rows.len()), columns)
    }

    pub fn delete_table_row(
        &mut self,
        table: &DocumentNodeId,
        row: &DocumentNodeId,
    ) -> Result<(), LiveModelError> {
        let rows = self.table_rows(table)?;
        let at = position(&rows, row).ok_or_else(|| LiveModelError::Unknown { id: row.clone() })?;
        rows.delete(at, 1)?;
        Ok(())
    }

    pub fn insert_table_column(
        &mut self,
        table: &DocumentNodeId,
        at: usize,
    ) -> Result<(), LiveModelError> {
        let rows = self.table_rows(table)?;
        for r in 0..rows.len() {
            if let Some(cells) = map_at(&rows, r).and_then(|row| list_of(&row, "cells")) {
                self.new_cell(&cells, at.min(cells.len()))?;
            }
        }
        Ok(())
    }

    pub fn delete_table_column(
        &mut self,
        table: &DocumentNodeId,
        at: usize,
    ) -> Result<(), LiveModelError> {
        let rows = self.table_rows(table)?;
        for r in 0..rows.len() {
            if let Some(cells) = map_at(&rows, r).and_then(|row| list_of(&row, "cells")) {
                if at < cells.len() {
                    cells.delete(at, 1)?;
                }
            }
        }
        Ok(())
    }

    pub fn set_header_rows(
        &mut self,
        table: &DocumentNodeId,
        rows: u32,
    ) -> Result<(), LiveModelError> {
        let located = self
            .locate(table)
            .ok_or_else(|| LiveModelError::Unknown { id: table.clone() })?;
        child_map(&located.map, "props")?.insert("header_rows", i64::from(rows))?;
        Ok(())
    }

    fn table_rows(&self, table: &DocumentNodeId) -> Result<LoroMovableList, LiveModelError> {
        let located = self
            .locate(table)
            .ok_or_else(|| LiveModelError::Unknown { id: table.clone() })?;
        list_of(&located.map, "rows").ok_or_else(|| LiveModelError::NotTable { id: table.clone() })
    }

    fn new_row(
        &mut self,
        rows: &LoroMovableList,
        at: usize,
        columns: usize,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let (id, row) = self.new_entry(rows, at)?;
        let cells = child_list(&row, "cells")?;
        for c in 0..columns {
            self.new_cell(&cells, c)?;
        }
        Ok(id)
    }

    fn new_cell(&mut self, cells: &LoroMovableList, at: usize) -> Result<(), LiveModelError> {
        let (_, cell) = self.new_entry(cells, at)?;
        child_map(&cell, "props")?;
        let blocks = child_list(&cell, "blocks")?;
        let (_, block) = self.new_entry(&blocks, 0)?;
        block.insert("kind", kind_json(&LiveBlockKind::Paragraph)?)?;
        block.insert_container("text", LoroText::new())?;
        Ok(())
    }
}
