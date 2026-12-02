//! Finding a block by id anywhere it can live: the root list, a table
//! cell's blocks, or a deck shape's paragraphs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{LoroMap, LoroMovableList};
use systemprompt_identifiers::DocumentNodeId;

use super::read::BLOCKS;
use crate::collab::LiveReplica;
use crate::collab::access::{id_of, list_of, map_at};
use crate::collab::deck::SLIDES;

pub(crate) struct LocatedBlock {
    pub(crate) list: LoroMovableList,
    pub(crate) at: usize,
    pub(crate) map: LoroMap,
    pub(crate) in_cell: bool,
}

impl LiveReplica {
    pub(crate) fn locate(&self, id: &DocumentNodeId) -> Option<LocatedBlock> {
        search(&self.doc().get_movable_list(BLOCKS), id, false)
            .or_else(|| in_slides(&self.doc().get_movable_list(SLIDES), id))
    }
}

fn search(list: &LoroMovableList, id: &DocumentNodeId, in_cell: bool) -> Option<LocatedBlock> {
    for at in 0..list.len() {
        let Some(map) = map_at(list, at) else {
            continue;
        };
        if id_of(&map).as_ref() == Some(id) {
            return Some(LocatedBlock {
                list: list.clone(),
                at,
                map,
                in_cell,
            });
        }
        if let Some(found) = list_of(&map, "rows").and_then(|rows| in_rows(&rows, id)) {
            return Some(found);
        }
    }
    None
}

fn in_rows(rows: &LoroMovableList, id: &DocumentNodeId) -> Option<LocatedBlock> {
    (0..rows.len())
        .filter_map(|r| map_at(rows, r))
        .filter_map(|row| list_of(&row, "cells"))
        .find_map(|cells| {
            (0..cells.len())
                .filter_map(|c| map_at(&cells, c))
                .filter_map(|cell| list_of(&cell, "blocks"))
                .find_map(|blocks| search(&blocks, id, true))
        })
}

fn in_slides(slides: &LoroMovableList, id: &DocumentNodeId) -> Option<LocatedBlock> {
    (0..slides.len())
        .filter_map(|s| map_at(slides, s))
        .filter_map(|slide| list_of(&slide, "shapes"))
        .find_map(|shapes| {
            (0..shapes.len())
                .filter_map(|k| map_at(&shapes, k))
                .filter_map(|shape| list_of(&shape, "paragraphs"))
                .find_map(|paragraphs| search(&paragraphs, id, false))
        })
}
