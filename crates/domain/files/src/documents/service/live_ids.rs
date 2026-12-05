//! The node ids a live session already gave its blocks, kept when its model
//! lands or is read.
//!
//! A session seeds its blocks with the projection's ids, and a block added
//! live (by a browser or an agent op) carries the engine id it was created
//! with. [`with_live_model`] scopes a checkpoint commit to the live model,
//! and the landing then records each aligned node under that model's id
//! instead of carrying or minting one, so the new head names every block by
//! the id the session and its agents already used. Every checkpoint also
//! runs under [`with_live_ids_kept`], so the landing keeps the previous
//! revision's id for each node edited in place that no model block pins (a
//! workbook's or deck's nodes, a Markdown document's source lines), the
//! same ids the session's live reads report. [`pinned_ids`] aligns a
//! path projection with a model the same way session seeding does: the
//! block-level nodes (descending through `Body`, `Html`, `Markdown` and
//! `Text`, or only the children of a root carrying `MODEL_BLOCKS_ATTR`, a
//! Markdown document's block outline) with the root blocks in order, and a
//! table cell's nodes with that cell's blocks. Nothing is pinned unless a list
//! aligns count for count and table for table; table rows and cells have no
//! model id and keep theirs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use systemprompt_identifiers::DocumentNodeId;
use systemprompt_models::documents::{NodeKind, Projection, ProjectionNode};

use crate::documents::codecs::MODEL_BLOCKS_ATTR;
use crate::documents::model::{Block, BlockKind, RichText};
use crate::documents::nodes::path_of;

tokio::task_local! {
    static LIVE_MODEL: Arc<RichText>;
    static LIVE_IDS_KEPT: ();
}

pub async fn with_live_model<F: Future>(model: RichText, work: F) -> F::Output {
    LIVE_MODEL.scope(Arc::new(model), work).await
}

pub async fn with_live_ids_kept<F: Future>(work: F) -> F::Output {
    LIVE_IDS_KEPT.scope((), work).await
}

pub(super) fn live_ids_kept() -> bool {
    LIVE_IDS_KEPT.try_with(|()| ()).is_ok()
}

pub(super) fn live_model() -> Option<Arc<RichText>> {
    LIVE_MODEL.try_with(Arc::clone).ok()
}

pub(crate) fn pinned_ids(next: &Projection, model: &RichText) -> HashMap<String, DocumentNodeId> {
    let mut pins = HashMap::new();
    pin_list(&block_nodes(&next.root), &model.blocks, &mut pins);
    pins
}

fn block_nodes(nodes: &[ProjectionNode]) -> Vec<&ProjectionNode> {
    if let Some(model) = nodes.iter().find(|node| {
        node.attrs
            .get(MODEL_BLOCKS_ATTR)
            .is_some_and(|flag| flag == "true")
    }) {
        return model.children.iter().collect();
    }
    let mut out = Vec::new();
    for node in nodes {
        match node.kind {
            NodeKind::Body | NodeKind::Html | NodeKind::Markdown | NodeKind::Text => {
                out.extend(block_nodes(&node.children));
            },
            _ => out.push(node),
        }
    }
    out
}

fn pin_list(
    nodes: &[&ProjectionNode],
    blocks: &[Block],
    pins: &mut HashMap<String, DocumentNodeId>,
) {
    let aligned = nodes.len() == blocks.len()
        && nodes.iter().zip(blocks).all(|(node, block)| {
            (node.kind == NodeKind::Table) == matches!(block.kind, BlockKind::Table { .. })
        });
    if !aligned {
        return;
    }
    for (node, block) in nodes.iter().zip(blocks) {
        if let Ok(id) = DocumentNodeId::try_new(block.id.clone()) {
            pins.insert(path_of(node).to_owned(), id);
        }
        let BlockKind::Table { rows, .. } = &block.kind else {
            continue;
        };
        for (row_node, row) in node.children.iter().zip(rows) {
            for (cell_node, cell) in row_node.children.iter().zip(row) {
                let inner: Vec<&ProjectionNode> = cell_node.children.iter().collect();
                pin_list(&inner, &cell.blocks, pins);
            }
        }
    }
}
