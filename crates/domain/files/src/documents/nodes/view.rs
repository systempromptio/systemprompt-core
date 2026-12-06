//! The id-addressed view of a projection and the translation of ops back to
//! codec paths.
//!
//! An op names a node by its id; a target that is no node's id but is a
//! Markdown outline path (`block[N]`, `row[N]`, `cell[N]`) of a node holding
//! another id (a stale `block[3]` after a block was inserted above it) is
//! refused as an unknown node, never resolved by position onto whichever node
//! sits at that path now.
//!
//! An unlabelled node answers to no id: [`node_with_id`] and [`to_paths`]
//! resolve an id only to a labelled node holding it, so a labelled node that
//! took a stored path-shaped id keeps it even where an unlabelled node sits at
//! that path, and an id held only by unlabelled nodes is unknown.
//!
//! [`with_ids`] gives a node a stored id only when the stored entry's `hash8`
//! equals the node's: nodes in document order take the first unused entry of
//! the same path family (the path without its indices) and hash, entries in
//! their stored document order, so equal nodes keep their order. A node no
//! entry matches while its family has stored entries is marked
//! [`UNLABELLED_ATTR`] (its id is its path): an op naming it by a Markdown
//! outline path is refused as unknown, a live seed keeps its own id for it,
//! and it never donates an id when carried forward, so the next landing mints
//! a fresh one. A node whose family has no stored entry at all (a revision
//! saved before that family had ids) keeps its path as its id and carries it
//! like any other id. A stored id whose node is gone names nothing. Entries
//! from [`carry_forward`](super::carry_forward) are built from the very
//! projection they label, so every node takes its own entry.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, HashSet, VecDeque};

use systemprompt_identifiers::DocumentNodeId;
use systemprompt_models::documents::{EditOp, NodeTarget, Projection, ProjectionNode};

use crate::documents::error::DocumentsError;
use crate::documents::models::NodeIdEntry;

pub const PATH_ATTR: &str = "path";
pub const UNLABELLED_ATTR: &str = "unlabelled";

#[must_use]
pub fn with_ids(mut projection: Projection, entries: &[NodeIdEntry]) -> Projection {
    let mut ids = StoredIds::of(entries);
    for node in &mut projection.root {
        relabel(node, &mut ids);
    }
    projection
}

#[must_use]
pub fn unlabelled(node: &ProjectionNode) -> bool {
    node.attrs.contains_key(UNLABELLED_ATTR)
}

#[must_use]
pub fn answers_to(node: &ProjectionNode, id: &DocumentNodeId) -> bool {
    node.id == *id && !unlabelled(node)
}

#[must_use]
pub fn node_with_id<'a>(ids: &'a Projection, id: &DocumentNodeId) -> Option<&'a ProjectionNode> {
    ids.nodes().find(|node| answers_to(node, id))
}

fn relabel(node: &mut ProjectionNode, ids: &mut StoredIds<'_>) {
    if let Some(id) = ids.take(node) {
        let path = std::mem::replace(&mut node.id, id.clone());
        node.attrs.insert(PATH_ATTR.to_owned(), path.to_string());
    } else if ids.has_family(node) {
        node.attrs
            .insert(UNLABELLED_ATTR.to_owned(), "true".to_owned());
    }
    for child in &mut node.children {
        relabel(child, ids);
    }
}

fn family(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut index = false;
    for c in path.chars() {
        match c {
            '[' => index = true,
            ']' => index = false,
            _ if !index => out.push(c),
            _ => {},
        }
    }
    out
}

struct StoredIds<'a> {
    entries: &'a [NodeIdEntry],
    by_key: HashMap<String, HashMap<&'a str, VecDeque<usize>>>,
}

impl<'a> StoredIds<'a> {
    fn of(entries: &'a [NodeIdEntry]) -> Self {
        let mut by_key: HashMap<String, HashMap<&'a str, VecDeque<usize>>> = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            by_key
                .entry(family(entry.path.as_str()))
                .or_default()
                .entry(entry.hash8.as_str())
                .or_default()
                .push_back(index);
        }
        Self { entries, by_key }
    }

    fn has_family(&self, node: &ProjectionNode) -> bool {
        self.by_key.contains_key(family(node.id.as_str()).as_str())
    }

    fn take(&mut self, node: &ProjectionNode) -> Option<&'a DocumentNodeId> {
        let index = self
            .by_key
            .get_mut(family(node.id.as_str()).as_str())?
            .get_mut(node.hash8.as_str())?
            .pop_front()?;
        Some(&self.entries[index].node_id)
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
    unlabelled: HashSet<&'a DocumentNodeId>,
    positions: HashSet<&'a str>,
}

impl<'a> IdPaths<'a> {
    fn of(ids: &'a Projection) -> Self {
        let mut by_id = HashMap::new();
        let mut refused = HashSet::new();
        let mut positions = HashSet::new();
        for node in ids.nodes() {
            if unlabelled(node) {
                refused.insert(&node.id);
            } else {
                by_id
                    .entry(&node.id)
                    .or_insert_with(|| DocumentNodeId::new(path_of(node)));
            }
            positions.insert(path_of(node));
        }
        Self {
            by_id,
            unlabelled: refused,
            positions,
        }
    }

    fn path(&self, id: DocumentNodeId) -> Result<DocumentNodeId, DocumentsError> {
        match self.by_id.get(&id) {
            Some(path) => Ok(path.clone()),
            None if self.unlabelled.contains(&id)
                || (is_outline_path(id.as_str()) && self.positions.contains(id.as_str())) =>
            {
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
