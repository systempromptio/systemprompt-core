//! The inheritance rule of knowledge access.
//!
//! The access of a document is resolved top-down:
//!
//! - it starts from what its parent (its space, for a top-level document)
//!   resolves to, unless the document has `inherit_access` off, in which case
//!   it starts empty;
//! - its own grants are added on top, and an own grant for a subject it
//!   inherited replaces the inherited level, lower or higher;
//! - an own `none` grant removes the subject, here and below, until a
//!   descendant grants it again;
//! - the space's creator and the `admin` role manage every document.
//!
//! Nothing is granted by default. [`closure`] resolves the rule into the
//! rows of `knowledge_access`, where `none` never appears; [`inherited`] is
//! what a document takes from above, grants alone; [`subtree`] is a document
//! and everything below it, root first.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod caller;

use std::collections::{BTreeMap, HashMap, HashSet};

use systemprompt_identifiers::{KnowledgeDocumentId, UserId};

pub use caller::{KnowledgeCaller, space_level};

use crate::model::{
    KnowledgeAccessEntry, KnowledgeGrant, KnowledgeLevel, KnowledgeSubject, KnowledgeSubjectLevel,
    KnowledgeTreeNode,
};

pub const ADMIN_ROLE: &str = "admin";

type Levels = BTreeMap<KnowledgeSubject, KnowledgeLevel>;
type Children<'a> = HashMap<&'a KnowledgeDocumentId, Vec<&'a KnowledgeDocumentId>>;

#[must_use]
pub fn closure(
    nodes: &[KnowledgeTreeNode],
    grants: &[KnowledgeGrant],
    owner: Option<&UserId>,
) -> Vec<KnowledgeAccessEntry> {
    resolve(nodes, grants)
        .into_iter()
        .flat_map(|(document, mut levels)| {
            if let Some(owner) = owner {
                levels.insert(KnowledgeSubject::user(owner), KnowledgeLevel::Manage);
            }
            levels.insert(KnowledgeSubject::role(ADMIN_ROLE), KnowledgeLevel::Manage);
            levels
                .into_iter()
                .map(move |(subject, level)| KnowledgeAccessEntry {
                    document: document.clone(),
                    subject,
                    level,
                })
        })
        .collect()
}

#[must_use]
pub fn inherited(
    nodes: &[KnowledgeTreeNode],
    grants: &[KnowledgeGrant],
    document: &KnowledgeDocumentId,
) -> Vec<KnowledgeSubjectLevel> {
    let parent = nodes
        .iter()
        .find(|node| &node.id == document)
        .and_then(|node| node.parent.as_ref());
    let source = parent.map_or_else(
        || space_levels(grants),
        |parent| resolve(nodes, grants).remove(parent).unwrap_or_default(),
    );
    source
        .into_iter()
        .map(|(subject, level)| KnowledgeSubjectLevel { subject, level })
        .collect()
}

#[must_use]
pub fn subtree(
    nodes: &[KnowledgeTreeNode],
    root: &KnowledgeDocumentId,
) -> Vec<KnowledgeDocumentId> {
    let children = children_by_parent(nodes);
    let mut found = vec![root];
    let mut seen = HashSet::from([root]);
    let mut next = 0;
    while let Some(document) = found.get(next).copied() {
        for child in children.get(document).into_iter().flatten() {
            if seen.insert(*child) {
                found.push(*child);
            }
        }
        next += 1;
    }
    found.into_iter().cloned().collect()
}

fn resolve(
    nodes: &[KnowledgeTreeNode],
    grants: &[KnowledgeGrant],
) -> BTreeMap<KnowledgeDocumentId, Levels> {
    let own = document_grants(grants);
    let children = children_by_parent(nodes);
    let by_id: HashMap<&KnowledgeDocumentId, &KnowledgeTreeNode> =
        nodes.iter().map(|node| (&node.id, node)).collect();
    let from_space = space_levels(grants);
    let mut pending: Vec<(&KnowledgeTreeNode, Levels)> = nodes
        .iter()
        .filter(|node| {
            node.parent
                .as_ref()
                .is_none_or(|parent| !by_id.contains_key(parent))
        })
        .map(|node| (node, from_space.clone()))
        .collect();
    let mut resolved = BTreeMap::new();
    while let Some((node, above)) = pending.pop() {
        let mut levels = if node.inherit_access {
            above
        } else {
            Levels::new()
        };
        for grant in own.get(&node.id).into_iter().flatten() {
            apply(&mut levels, grant);
        }
        for child in children.get(&node.id).into_iter().flatten() {
            if let Some(child) = by_id.get(child) {
                pending.push((child, levels.clone()));
            }
        }
        resolved.insert(node.id.clone(), levels);
    }
    resolved
}

fn space_levels(grants: &[KnowledgeGrant]) -> Levels {
    let mut levels = Levels::new();
    for grant in grants.iter().filter(|grant| grant.document.is_none()) {
        apply(&mut levels, grant);
    }
    levels
}

fn apply(levels: &mut Levels, grant: &KnowledgeGrant) {
    if grant.level == KnowledgeLevel::NoAccess {
        levels.remove(&grant.subject);
    } else {
        levels.insert(grant.subject.clone(), grant.level);
    }
}

fn document_grants(
    grants: &[KnowledgeGrant],
) -> HashMap<&KnowledgeDocumentId, Vec<&KnowledgeGrant>> {
    let mut by_document: HashMap<&KnowledgeDocumentId, Vec<&KnowledgeGrant>> = HashMap::new();
    for grant in grants {
        if let Some(document) = &grant.document {
            by_document.entry(document).or_default().push(grant);
        }
    }
    by_document
}

fn children_by_parent(nodes: &[KnowledgeTreeNode]) -> Children<'_> {
    let mut children: Children<'_> = HashMap::new();
    for node in nodes {
        if let Some(parent) = &node.parent {
            children.entry(parent).or_default().push(&node.id);
        }
    }
    children
}
