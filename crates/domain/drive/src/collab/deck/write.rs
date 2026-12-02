//! Slide and shape writes: insert, duplicate, move and remove a slide; add
//! a text box or a picture; move and resize a shape; remove a shape.
//!
//! The words a new slide or text box starts with are the caller's, read
//! from its own catalogue.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{LoroMap, LoroMovableList, LoroText};
use systemprompt_identifiers::DocumentNodeId;

use super::{LiveShapeKind, SLIDE_HEIGHT, SLIDE_WIDTH, SLIDES, ShapeFrame, read_frame};
use crate::collab::access::{
    child_map, id_of, int_of, list_of, map_at, map_of, position, string_of, text_of,
};
use crate::collab::{LiveModelError, LiveReplica};

const TITLE_FRAME: ShapeFrame = ShapeFrame {
    x: 838_200,
    y: 365_125,
    w: 10_515_600,
    h: 1_325_563,
};
const BODY_FRAME: ShapeFrame = ShapeFrame {
    x: 838_200,
    y: 1_825_625,
    w: 10_515_600,
    h: 4_351_338,
};
const PARAGRAPH: &str = "{\"type\":\"paragraph\"}";

impl LiveReplica {
    pub fn insert_slide(
        &mut self,
        at: usize,
        title: &str,
        body: &str,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let list = self.doc().get_movable_list(SLIDES);
        let (id, slide) = self.new_entry(&list, at)?;
        slide.insert("layout", "titleAndContent")?;
        let shapes = slide.insert_container("shapes", LoroMovableList::new())?;
        self.add_shape(&shapes, &LiveShapeKind::Title, TITLE_FRAME, Some(title))?;
        self.add_shape(&shapes, &LiveShapeKind::Body, BODY_FRAME, Some(body))?;
        Ok(id)
    }

    pub fn insert_text_box(
        &mut self,
        slide: &DocumentNodeId,
        words: &str,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let shapes = self.shapes_of(slide)?;
        let frame = ShapeFrame {
            x: SLIDE_WIDTH / 4,
            y: SLIDE_HEIGHT / 3,
            w: SLIDE_WIDTH / 2,
            h: SLIDE_HEIGHT / 6,
        };
        self.add_shape(&shapes, &LiveShapeKind::Text, frame, Some(words))
    }

    pub fn insert_image(
        &mut self,
        slide: &DocumentNodeId,
        sha256: &str,
        frame: ShapeFrame,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let shapes = self.shapes_of(slide)?;
        let id = self.add_shape(&shapes, &LiveShapeKind::Image, frame, None)?;
        if let Some(shape) = self.shape_map(&id) {
            shape.insert("src", sha256)?;
        }
        Ok(id)
    }

    pub fn set_frame(
        &mut self,
        shape: &DocumentNodeId,
        frame: ShapeFrame,
    ) -> Result<(), LiveModelError> {
        let map = self
            .shape_map(shape)
            .ok_or_else(|| LiveModelError::Unknown { id: shape.clone() })?;
        write_frame(&child_map(&map, "frame")?, frame)
    }

    pub fn delete_shape(&mut self, shape: &DocumentNodeId) -> Result<(), LiveModelError> {
        let slides = self.doc().get_movable_list(SLIDES);
        for s in 0..slides.len() {
            let Some(shapes) = map_at(&slides, s).and_then(|slide| list_of(&slide, "shapes"))
            else {
                continue;
            };
            if let Some(at) = position(&shapes, shape) {
                shapes.delete(at, 1)?;
                return Ok(());
            }
        }
        Err(LiveModelError::Unknown { id: shape.clone() })
    }

    pub fn delete_slide(&mut self, slide: &DocumentNodeId) -> Result<(), LiveModelError> {
        let list = self.doc().get_movable_list(SLIDES);
        let at =
            position(&list, slide).ok_or_else(|| LiveModelError::Unknown { id: slide.clone() })?;
        list.delete(at, 1)?;
        Ok(())
    }

    pub fn move_slide(&mut self, slide: &DocumentNodeId, to: usize) -> Result<(), LiveModelError> {
        let list = self.doc().get_movable_list(SLIDES);
        let from =
            position(&list, slide).ok_or_else(|| LiveModelError::Unknown { id: slide.clone() })?;
        let to = to.min(list.len().saturating_sub(1));
        if from != to {
            list.mov(from, to)?;
        }
        Ok(())
    }

    pub fn duplicate_slide(
        &mut self,
        slide: &DocumentNodeId,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let list = self.doc().get_movable_list(SLIDES);
        let at =
            position(&list, slide).ok_or_else(|| LiveModelError::Unknown { id: slide.clone() })?;
        let source =
            map_at(&list, at).ok_or_else(|| LiveModelError::Unknown { id: slide.clone() })?;
        let (id, copy) = self.new_entry(&list, at + 1)?;
        copy.insert(
            "layout",
            string_of(&source, "layout").as_deref().unwrap_or("blank"),
        )?;
        let shapes = copy.insert_container("shapes", LoroMovableList::new())?;
        let held = list_of(&source, "shapes");
        for k in 0..held.as_ref().map_or(0, LoroMovableList::len) {
            if let Some(shape) = held.as_ref().and_then(|held| map_at(held, k)) {
                self.copy_shape(&shapes, &shape)?;
            }
        }
        Ok(id)
    }

    fn copy_shape(
        &mut self,
        shapes: &LoroMovableList,
        shape: &LoroMap,
    ) -> Result<(), LiveModelError> {
        let kind =
            LiveShapeKind::read(&string_of(shape, "kind").unwrap_or_else(|| "text".to_owned()));
        let frame = read_frame(map_of(shape, "frame").as_ref());
        let id = self.add_shape(shapes, &kind, frame, None)?;
        let (Some(target), Some(paragraphs)) = (self.shape_map(&id), list_of(shape, "paragraphs"))
        else {
            return Ok(());
        };
        if let Some(src) = string_of(shape, "src") {
            target.insert("src", src)?;
        }
        let into = list_of(&target, "paragraphs").ok_or(LiveModelError::WrongKind)?;
        for at in 0..paragraphs.len() {
            let Some(block) = map_at(&paragraphs, at) else {
                continue;
            };
            let (_, copy) = self.new_entry(&into, at)?;
            copy.insert(
                "kind",
                string_of(&block, "kind").unwrap_or_else(|| PARAGRAPH.to_owned()),
            )?;
            let text = copy.insert_container("text", LoroText::new())?;
            if let Some(held) = text_of(&block) {
                text.apply_delta(&held.to_delta())?;
            }
        }
        Ok(())
    }

    fn add_shape(
        &mut self,
        shapes: &LoroMovableList,
        kind: &LiveShapeKind,
        frame: ShapeFrame,
        words: Option<&str>,
    ) -> Result<DocumentNodeId, LiveModelError> {
        let (id, shape) = self.new_entry(shapes, shapes.len())?;
        shape.insert("kind", kind.name())?;
        write_frame(&child_map(&shape, "frame")?, frame)?;
        let paragraphs = shape.insert_container("paragraphs", LoroMovableList::new())?;
        if let Some(words) = words {
            let (_, block) = self.new_entry(&paragraphs, 0)?;
            block.insert("kind", PARAGRAPH)?;
            block
                .insert_container("text", LoroText::new())?
                .insert(0, words)?;
        }
        Ok(id)
    }

    fn shapes_of(&self, slide: &DocumentNodeId) -> Result<LoroMovableList, LiveModelError> {
        let list = self.doc().get_movable_list(SLIDES);
        position(&list, slide)
            .and_then(|at| map_at(&list, at))
            .and_then(|map| list_of(&map, "shapes"))
            .ok_or_else(|| LiveModelError::Unknown { id: slide.clone() })
    }

    fn shape_map(&self, shape: &DocumentNodeId) -> Option<LoroMap> {
        let slides = self.doc().get_movable_list(SLIDES);
        (0..slides.len())
            .filter_map(|s| map_at(&slides, s))
            .filter_map(|slide| list_of(&slide, "shapes"))
            .find_map(|shapes| {
                (0..shapes.len())
                    .filter_map(|k| map_at(&shapes, k))
                    .find(|map| id_of(map).as_ref() == Some(shape))
            })
    }
}

fn write_frame(map: &LoroMap, frame: ShapeFrame) -> Result<(), LiveModelError> {
    for (key, value) in [
        ("x", frame.x),
        ("y", frame.y),
        ("w", frame.w),
        ("h", frame.h),
    ] {
        if int_of(map, key) != Some(value) {
            map.insert(key, value)?;
        }
    }
    Ok(())
}
