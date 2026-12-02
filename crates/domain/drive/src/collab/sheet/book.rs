//! Workbook writes beside the cell writes: a number format laid over
//! cells, a sheet moved among the others and a sheet removed.
//!
//! A format is written per cell as `fmt`, so a cell keeps its input and
//! style when two people format and type into it at once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentNodeId;

use super::{SHEETS, SheetAxis, grow};
use crate::collab::access::{child_map, map_of, position, string_of};
use crate::collab::{LiveModelError, LiveReplica};

impl LiveReplica {
    pub fn set_cell_format(
        &mut self,
        sheet: &DocumentNodeId,
        cells: &[(usize, usize)],
        format: Option<&str>,
    ) -> Result<(), LiveModelError> {
        let map = self.sheet_map(sheet)?;
        let held = child_map(&map, "cells")?;
        for &(row, col) in cells {
            let key = format!(
                "{}:{}",
                grow(&map, SheetAxis::Rows, row)?,
                grow(&map, SheetAxis::Cols, col)?
            );
            match format.filter(|code| !code.is_empty()) {
                Some(code) => {
                    let cell = child_map(&held, &key)?;
                    if string_of(&cell, "fmt").as_deref() != Some(code) {
                        cell.insert("fmt", code)?;
                    }
                },
                None => {
                    if let Some(cell) = map_of(&held, &key)
                        && cell.get("fmt").is_some()
                    {
                        cell.delete("fmt")?;
                    }
                },
            }
        }
        Ok(())
    }

    pub fn move_sheet(&mut self, sheet: &DocumentNodeId, to: usize) -> Result<(), LiveModelError> {
        let list = self.doc().get_movable_list(SHEETS);
        let from =
            position(&list, sheet).ok_or_else(|| LiveModelError::Unknown { id: sheet.clone() })?;
        let to = to.min(list.len().saturating_sub(1));
        if from != to {
            list.mov(from, to)?;
        }
        Ok(())
    }

    pub fn delete_sheet(&mut self, sheet: &DocumentNodeId) -> Result<(), LiveModelError> {
        let list = self.doc().get_movable_list(SHEETS);
        let at =
            position(&list, sheet).ok_or_else(|| LiveModelError::Unknown { id: sheet.clone() })?;
        list.delete(at, 1)?;
        Ok(())
    }
}
