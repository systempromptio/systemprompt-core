//! Which top-level entries an import changed, read from the replica's own
//! diff between the states before and after it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{ContainerID, Frontiers, Index, LoroDoc};
use systemprompt_identifiers::DocumentNodeId;

use super::access::{id_of, map_at};

const ROOT_LISTS: [&str; 3] = ["blocks", "sheets", "slides"];

/// What an import changed.
///
/// The ids of the top-level blocks, sheets or slides whose content moved, and
/// whether the root list itself changed (an entry added, removed or moved),
/// when a view rebuilds its order too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveChanges {
    pub structure: bool,
    pub touched: Vec<DocumentNodeId>,
}

impl LiveChanges {
    #[must_use]
    pub const fn everything() -> Self {
        Self {
            structure: true,
            touched: Vec::new(),
        }
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.structure && self.touched.is_empty()
    }

    fn touch(&mut self, id: DocumentNodeId) {
        if !self.touched.contains(&id) {
            self.touched.push(id);
        }
    }
}

pub(super) fn changes(doc: &LoroDoc, before: &Frontiers, after: &Frontiers) -> LiveChanges {
    let Ok(batch) = doc.diff(before, after) else {
        return LiveChanges::everything();
    };
    let mut out = LiveChanges::default();
    for (container, _) in batch.iter() {
        if let Some(name) = root_list(container) {
            out.structure |= ROOT_LISTS.contains(&name);
            continue;
        }
        let Some(path) = doc.get_path_to_container(container) else {
            out.structure = true;
            continue;
        };
        match top_entry(&path) {
            Some((name, at)) => {
                let list = doc.get_movable_list(name);
                match map_at(&list, at).and_then(|map| id_of(&map)) {
                    Some(id) => out.touch(id),
                    None => out.structure = true,
                }
            },
            None => out.structure |= !path.is_empty() && root_is_listed(&path),
        }
    }
    out
}

fn root_list(container: &ContainerID) -> Option<&'static str> {
    match container {
        ContainerID::Root { name, .. } => ROOT_LISTS
            .iter()
            .copied()
            .find(|root| *root == name.as_str()),
        ContainerID::Normal { .. } => None,
    }
}

fn root_is_listed(path: &[(ContainerID, Index)]) -> bool {
    path.iter()
        .any(|(container, _)| root_list(container).is_some())
}

fn top_entry(path: &[(ContainerID, Index)]) -> Option<(&'static str, usize)> {
    for (k, (container, index)) in path.iter().enumerate() {
        let Some(name) = root_list(container) else {
            continue;
        };
        if let Index::Seq(at) = index {
            return Some((name, *at));
        }
        if let Some((_, Index::Seq(at))) = path.get(k + 1) {
            return Some((name, *at));
        }
    }
    None
}
