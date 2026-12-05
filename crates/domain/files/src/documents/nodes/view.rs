//! The id-addressed view of a projection and the translation of ops back to
//! codec paths.
//!
//! An op names a node by its id; a target that is no node's id but is a
//! Markdown outline path (`block[N]`, `row[N]`, `cell[N]`) of a node holding
//! another id (a stale `block[3]` after a block was inserted above it) is
//! refused as an unknown node, never resolved by position onto whichever node
//! sits at that path now.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, HashSet};

use systemprompt_identifiers::DocumentNodeId;
use systemprompt_models::documents::{EditOp, NodeTarget, Projection, ProjectionNode};

use crate::documents::error::DocumentsError;
use crate::documents::models::NodeIdEntry;

pub const PATH_ATTR: &str = "path";

#[must_use]
pub fn with_ids(mut projection: Projection, entries: &[NodeIdEntry]) -> Projection {
    let ids: HashMap<&str, &DocumentNodeId> = entries
        .iter()
        .map(|entry| (entry.path.as_str(), &entry.node_id))
        .collect();
    for node in &mut projection.root {
        relabel(node, &ids);
    }
    projection
}

fn relabel(node: &mut ProjectionNode, ids: &HashMap<&str, &DocumentNodeId>) {
    if let Some(id) = ids.get(node.id.as_str()) {
        let path = std::mem::replace(&mut node.id, (*id).clone());
        node.attrs.insert(PATH_ATTR.to_owned(), path.to_string());
    }
    for child in &mut node.children {
        relabel(child, ids);
    }
}

#[must_use]
pub fn path_of(node: &ProjectionNode) -> &str {
    node.attrs
        .get(PATH_ATTR)
        .map_or_else(|| node.id.as_str(), String::as_str)
}

pub fn to_paths(ops: Vec<EditOp>, ids: &Projection) -> Result<Vec<EditOp>, DocumentsError> {
    let paths = IdPaths::of(ids);
    ops.into_iter().map(|op| paths.op(op)).collect()
}

fn is_outline_path(id: &str) -> bool {
    ["block[", "row[", "cell["]
        .iter()
        .any(|prefix| id.starts_with(prefix))
        && !id.contains('/')
}

struct IdPaths<'a> {
    by_id: HashMap<&'a DocumentNodeId, DocumentNodeId>,
    positions: HashSet<&'a str>,
}

impl<'a> IdPaths<'a> {
    fn of(ids: &'a Projection) -> Self {
        let mut by_id = HashMap::new();
        let mut positions = HashSet::new();
        for node in ids.nodes() {
            by_id.insert(&node.id, DocumentNodeId::new(path_of(node)));
            positions.insert(path_of(node));
        }
        Self { by_id, positions }
    }

    fn path(&self, id: DocumentNodeId) -> Result<DocumentNodeId, DocumentsError> {
        match self.by_id.get(&id) {
            Some(path) => Ok(path.clone()),
            None if is_outline_path(id.as_str()) && self.positions.contains(id.as_str()) => {
                Err(DocumentsError::UnknownNode { node: id })
            },
            None => Ok(id),
        }
    }

    fn target(&self, target: NodeTarget) -> Result<NodeTarget, DocumentsError> {
        Ok(match target {
            NodeTarget::Id(id) => NodeTarget::Id(self.path(id)?),
            quote @ NodeTarget::Find(_) => quote,
        })
    }

    fn op(&self, op: EditOp) -> Result<EditOp, DocumentsError> {
        Ok(match op {
            EditOp::ReplaceText {
                node,
                expected_hash,
                text,
                content_as,
            } => EditOp::ReplaceText {
                node: self.target(node)?,
                expected_hash,
                text,
                content_as,
            },
            EditOp::InsertAfter {
                node,
                kind,
                text,
                content_as,
            } => EditOp::InsertAfter {
                node: self.target(node)?,
                kind,
                text,
                content_as,
            },
            EditOp::Delete {
                node,
                expected_hash,
            } => EditOp::Delete {
                node: self.target(node)?,
                expected_hash,
            },
            EditOp::InsertSlide {
                after,
                layout,
                title,
                body,
            } => EditOp::InsertSlide {
                after: after.map(|id| self.path(id)).transpose()?,
                layout,
                title,
                body,
            },
            EditOp::MoveShape { node, x, y } => EditOp::MoveShape {
                node: self.path(node)?,
                x,
                y,
            },
            EditOp::ResizeShape { node, w, h } => EditOp::ResizeShape {
                node: self.path(node)?,
                w,
                h,
            },
            EditOp::DeleteShape { node } => EditOp::DeleteShape {
                node: self.path(node)?,
            },
            other => other,
        })
    }
}
