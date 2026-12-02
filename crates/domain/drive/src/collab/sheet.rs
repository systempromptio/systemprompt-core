//! The workbook: the root list `sheets` read into [`LiveSheet`]s and the
//! cell, style and axis writes a grid makes (`sheet/replica.js`).
//!
//! A sheet map holds `id`, `name`, `rows` and `cols` (movable lists of
//! stable ids), `cells` (a map keyed `"<rowId>:<colId>"` of maps `{v, fmt,
//! style}`, `v` the input text, a formula as `=…`) and `merges`. A cell
//! past the last row or column grows the axis with the ids every replica
//! gives that position (core's `sheet::edit::grown_id`), so two replicas
//! growing at once write the same cells. No computed value is stored.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use loro::{Container, LoroList, LoroMap, LoroMovableList, LoroValue, ValueOrContainer};
use systemprompt_identifiers::DocumentNodeId;

use super::access::{child_list, child_map, id_of, map_at, map_of, position, string_of};
use super::{LiveModelError, LiveReplica};

mod book;

pub(crate) const SHEETS: &str = "sheets";

/// One worksheet as read; a cell is keyed by its zero-based (row, column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSheet {
    pub id: DocumentNodeId,
    pub name: Option<String>,
    pub rows: Vec<String>,
    pub cols: Vec<String>,
    pub cells: BTreeMap<(usize, usize), LiveSheetCell>,
    pub merges: Vec<String>,
}

/// One cell's stored input, number format and style JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveSheetCell {
    pub input: String,
    pub fmt: Option<String>,
    pub style: Option<String>,
}

/// One cell input to write; an empty value clears the cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCellWrite {
    pub row: usize,
    pub col: usize,
    pub value: String,
}

/// Which axis of a sheet an insert or delete addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetAxis {
    Rows,
    Cols,
}

impl SheetAxis {
    const fn key(self) -> &'static str {
        match self {
            Self::Rows => "rows",
            Self::Cols => "cols",
        }
    }
}

impl LiveReplica {
    #[must_use]
    pub fn read_sheets(&self) -> Vec<LiveSheet> {
        let list = self.doc().get_movable_list(SHEETS);
        (0..list.len())
            .filter_map(|at| map_at(&list, at))
            .filter_map(|map| read_sheet(&map))
            .collect()
    }

    pub fn add_sheet(&mut self, name: &str) -> Result<DocumentNodeId, LiveModelError> {
        let list = self.doc().get_movable_list(SHEETS);
        let (id, map) = self.new_entry(&list, list.len())?;
        map.insert("name", name)?;
        map.insert_container("rows", LoroMovableList::new())?;
        map.insert_container("cols", LoroMovableList::new())?;
        map.insert_container("cells", LoroMap::new())?;
        map.insert_container("merges", LoroList::new())?;
        Ok(id)
    }

    pub fn rename_sheet(
        &mut self,
        sheet: &DocumentNodeId,
        name: &str,
    ) -> Result<(), LiveModelError> {
        self.sheet_map(sheet)?.insert("name", name)?;
        Ok(())
    }

    pub fn write_cells(
        &mut self,
        sheet: &DocumentNodeId,
        writes: &[LiveCellWrite],
    ) -> Result<(), LiveModelError> {
        let map = self.sheet_map(sheet)?;
        let cells = child_map(&map, "cells")?;
        for write in writes {
            let key = format!(
                "{}:{}",
                grow(&map, SheetAxis::Rows, write.row)?,
                grow(&map, SheetAxis::Cols, write.col)?
            );
            let held = map_of(&cells, &key);
            if write.value.is_empty() {
                if cells.get(&key).is_some() {
                    cells.delete(&key)?;
                }
                continue;
            }
            let cell = match held {
                Some(cell) => cell,
                None => cells.ensure_mergeable_map(&key)?,
            };
            if string_of(&cell, "v").as_deref() != Some(write.value.as_str()) {
                cell.insert("v", write.value.as_str())?;
            }
        }
        Ok(())
    }

    pub fn set_cell_style(
        &mut self,
        sheet: &DocumentNodeId,
        row: usize,
        col: usize,
        style: Option<&str>,
    ) -> Result<(), LiveModelError> {
        let map = self.sheet_map(sheet)?;
        let key = format!(
            "{}:{}",
            grow(&map, SheetAxis::Rows, row)?,
            grow(&map, SheetAxis::Cols, col)?
        );
        let cell = child_map(&child_map(&map, "cells")?, &key)?;
        match style {
            Some(style) => cell.insert("style", style)?,
            None => cell.delete("style")?,
        }
        Ok(())
    }

    pub fn insert_sheet_line(
        &mut self,
        sheet: &DocumentNodeId,
        axis: SheetAxis,
        at: usize,
    ) -> Result<String, LiveModelError> {
        let map = self.sheet_map(sheet)?;
        let list = child_list(&map, axis.key())?;
        let id = self.mint().as_str().to_owned();
        list.insert(at.min(list.len()), id.as_str())?;
        Ok(id)
    }

    pub fn delete_sheet_line(
        &mut self,
        sheet: &DocumentNodeId,
        axis: SheetAxis,
        at: usize,
    ) -> Result<(), LiveModelError> {
        let map = self.sheet_map(sheet)?;
        let list = child_list(&map, axis.key())?;
        let Some(ValueOrContainer::Value(LoroValue::String(gone))) = list.get(at) else {
            return Err(LiveModelError::NoIndex { index: at });
        };
        list.delete(at, 1)?;
        let cells = child_map(&map, "cells")?;
        let keys: Vec<String> = cells.keys().map(|key| key.to_string()).collect();
        for key in keys {
            let (row, col) = key.split_once(':').unwrap_or_default();
            let hit = match axis {
                SheetAxis::Rows => row == gone.as_str(),
                SheetAxis::Cols => col == gone.as_str(),
            };
            if hit {
                cells.delete(&key)?;
            }
        }
        Ok(())
    }

    fn sheet_map(&self, sheet: &DocumentNodeId) -> Result<LoroMap, LiveModelError> {
        let list = self.doc().get_movable_list(SHEETS);
        position(&list, sheet)
            .and_then(|at| map_at(&list, at))
            .ok_or_else(|| LiveModelError::Unknown { id: sheet.clone() })
    }
}

fn axis_ids(map: &LoroMap, key: &str) -> Vec<String> {
    let Some(ValueOrContainer::Container(Container::MovableList(list))) = map.get(key) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for value in list.to_vec() {
        if let LoroValue::String(id) = value {
            let id = id.to_string();
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn grow(map: &LoroMap, axis: SheetAxis, index: usize) -> Result<String, LiveModelError> {
    let list = child_list(map, axis.key())?;
    let mut known = axis_ids(map, axis.key());
    let sheet = string_of(map, "id").unwrap_or_default();
    let letter = match axis {
        SheetAxis::Rows => 'r',
        SheetAxis::Cols => 'c',
    };
    while known.len() <= index {
        let base = format!("{sheet}.{letter}{}", known.len());
        let mut id = base.clone();
        let mut n = 1;
        while known.contains(&id) {
            id = format!("{base}.{n}");
            n += 1;
        }
        list.push(id.as_str())?;
        known.push(id);
    }
    Ok(known[index].clone())
}

fn read_sheet(map: &LoroMap) -> Option<LiveSheet> {
    let rows = axis_ids(map, "rows");
    let cols = axis_ids(map, "cols");
    let mut cells = BTreeMap::new();
    if let Some(held) = map_of(map, "cells") {
        held.for_each(|key, value| {
            let ValueOrContainer::Container(Container::Map(cell)) = value else {
                return;
            };
            let Some((r, c)) = key.split_once(':') else {
                return;
            };
            let (Some(row), Some(col)) = (
                rows.iter().position(|id| id == r),
                cols.iter().position(|id| id == c),
            ) else {
                return;
            };
            let read = LiveSheetCell {
                input: string_of(&cell, "v").unwrap_or_default(),
                fmt: string_of(&cell, "fmt"),
                style: string_of(&cell, "style").filter(|style| !style.is_empty()),
            };
            if !read.input.is_empty() || read.style.is_some() || read.fmt.is_some() {
                cells.insert((row, col), read);
            }
        });
    }
    let merges = match map.get("merges") {
        Some(ValueOrContainer::Container(Container::List(list))) => list
            .to_vec()
            .into_iter()
            .filter_map(|value| match value {
                LoroValue::String(text) => Some(text.to_string()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(LiveSheet {
        id: id_of(map)?,
        name: string_of(map, "name").filter(|name| !name.is_empty()),
        rows,
        cols,
        cells,
        merges,
    })
}
