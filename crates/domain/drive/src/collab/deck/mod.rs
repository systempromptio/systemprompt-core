//! The deck: the root list `slides` read into [`LiveSlide`]s and the slide
//! and shape writes a filmstrip and stage make (`slides/deck.js`).
//!
//! A slide map holds `id`, `layout` and `shapes`; a shape `id`, `kind`, a
//! `frame` map of `x`, `y`, `w`, `h` in EMU written per property (so two
//! people moving and resizing one shape both land), `src` for a picture and
//! `paragraphs`, a movable list of the same block maps a text document
//! holds, edited with the text writes of [`rich`](super::rich).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod write;

use loro::LoroMap;
use systemprompt_identifiers::DocumentNodeId;

use super::LiveReplica;
use super::access::{id_of, int_of, list_of, map_at, map_of, string_of};
use super::rich::{LiveBlock, read_block};

pub(crate) const SLIDES: &str = "slides";
pub const SLIDE_WIDTH: i64 = 12_192_000;
pub const SLIDE_HEIGHT: i64 = 6_858_000;

/// One slide as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSlide {
    pub id: DocumentNodeId,
    pub layout: Option<String>,
    pub shapes: Vec<LiveShape>,
}

/// One shape: its kind, its frame in EMU, a picture's source and its
/// paragraphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveShape {
    pub id: DocumentNodeId,
    pub kind: LiveShapeKind,
    pub frame: ShapeFrame,
    pub src: Option<String>,
    pub paragraphs: Vec<LiveBlock>,
}

/// What a shape holds; a kind core does not name keeps its spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveShapeKind {
    Title,
    Body,
    Text,
    Table,
    Image,
    Other(String),
}

impl LiveShapeKind {
    fn read(name: &str) -> Self {
        match name {
            "title" => Self::Title,
            "body" => Self::Body,
            "text" => Self::Text,
            "table" => Self::Table,
            "image" => Self::Image,
            other => Self::Other(other.to_owned()),
        }
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Title => "title",
            Self::Body => "body",
            Self::Text => "text",
            Self::Table => "table",
            Self::Image => "image",
            Self::Other(name) => name,
        }
    }
}

/// A shape's position and size in EMU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeFrame {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl LiveReplica {
    #[must_use]
    pub fn read_deck(&self) -> Vec<LiveSlide> {
        let list = self.doc().get_movable_list(SLIDES);
        (0..list.len())
            .filter_map(|at| map_at(&list, at))
            .filter_map(|slide| read_slide(&slide))
            .collect()
    }
}

fn read_slide(map: &LoroMap) -> Option<LiveSlide> {
    let shapes = list_of(map, "shapes").map_or_else(Vec::new, |list| {
        (0..list.len())
            .filter_map(|at| map_at(&list, at))
            .filter_map(|shape| read_shape(&shape))
            .collect()
    });
    Some(LiveSlide {
        id: id_of(map)?,
        layout: string_of(map, "layout"),
        shapes,
    })
}

fn read_shape(map: &LoroMap) -> Option<LiveShape> {
    let paragraphs = list_of(map, "paragraphs").map_or_else(Vec::new, |list| {
        (0..list.len())
            .filter_map(|at| map_at(&list, at))
            .filter_map(|block| read_block(&block, true))
            .collect()
    });
    Some(LiveShape {
        id: id_of(map)?,
        kind: LiveShapeKind::read(&string_of(map, "kind").unwrap_or_default()),
        frame: read_frame(map_of(map, "frame").as_ref()),
        src: string_of(map, "src"),
        paragraphs,
    })
}

fn read_frame(frame: Option<&LoroMap>) -> ShapeFrame {
    let read = |key, fallback| {
        frame
            .and_then(|frame| int_of(frame, key))
            .unwrap_or(fallback)
    };
    ShapeFrame {
        x: read("x", 0),
        y: read("y", 0),
        w: read("w", SLIDE_WIDTH),
        h: read("h", SLIDE_HEIGHT / 4),
    }
}
