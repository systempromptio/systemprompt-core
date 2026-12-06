//! The Markdown codec.
//!
//! A Markdown document projects to two roots. `body` holds the 1-based
//! `line[N]` source lines, exactly as [`TextCodec`](super::TextCodec) does,
//! and every edit addresses those lines, `str_replace` or `set_text`.
//! `outline` holds one node per block of the document's `RichText` model,
//! read by the same [`import_spans`] a live session seeds from: `block[N]`
//! nodes in model order (a heading, list item or image keeps its kind, every
//! other block reads as a paragraph), and a table's `row[N]` and `cell[N]`
//! nodes holding each cell's blocks. Each root block carries a `lines`
//! attribute naming the source lines it spans. The outline root carries
//! [`MODEL_BLOCKS_ATTR`], so session seeding, live reads and checkpoints align
//! its nodes with the model's blocks and every block keeps one id across a
//! join, the text views and the outline. Block text drops Markdown syntax,
//! so it cannot be written back to the source byte-exactly: through this
//! codec outline nodes are read-only (the outline root carries
//! `read_only=true`, so quote targets skip it), an anchored op on one fails
//! with `UnsupportedOp`, and a revision edit addresses the lines a block's
//! `lines` attribute names instead. While a live session is open an outline
//! id is that session's block id, so the live rich-text ops (`replace_text`,
//! `insert_after`, `delete`, `set_marks`, …) apply to the block it names
//! under its `hash8` guard, with the caller's edit access.
//!
//! The preview is the `CommonMark` rendering sanitised with `ammonia`, so raw
//! HTML in the source cannot inject script into the preview.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use pulldown_cmark::{Options, Parser};
use systemprompt_identifiers::DocumentNodeId;
use systemprompt_provider_contracts::documents::{
    CodecError, DocumentCodec, DocumentFormat, EditOp, NodeKind, Projection, ProjectionNode,
    READ_ONLY_ATTR, TemplateParams, content_hash, hash8,
};

use super::anchors::decode_utf8;
use super::placeholders::substitute;
use super::text::{apply_lines, line_body};
use crate::documents::model::markdown::import_spans;
use crate::documents::model::{Block, BlockKind, RichText};

pub const MODEL_BLOCKS_ATTR: &str = "model_blocks";

#[must_use]
pub fn model_block_root(roots: &[ProjectionNode]) -> Option<&ProjectionNode> {
    roots.iter().find(|node| {
        node.kind == NodeKind::Markdown
            && node
                .attrs
                .get(MODEL_BLOCKS_ATTR)
                .is_some_and(|flag| flag == "true")
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MarkdownCodec;

const FORMATS: &[DocumentFormat] = &[DocumentFormat::Markdown];

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

fn line_of(line_starts: &[usize], offset: usize) -> usize {
    line_starts.partition_point(|start| *start <= offset)
}

fn outline(source: &str) -> ProjectionNode {
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(index, _)| index + 1))
        .collect();
    let (model, spans) = import_spans(source);
    let mut paths = OutlinePaths::default();
    let children = model
        .blocks
        .iter()
        .zip(spans)
        .map(|(block, span)| {
            let mut node = paths.block(block);
            let first = line_of(&line_starts, span.start);
            let last = line_of(&line_starts, span.end.saturating_sub(1).max(span.start));
            node.attrs
                .insert("lines".to_owned(), format!("{first}-{last}"));
            node
        })
        .collect();
    ProjectionNode {
        id: DocumentNodeId::new("outline"),
        kind: NodeKind::Markdown,
        text: None,
        hash8: hash8(source),
        children,
        attrs: BTreeMap::from([
            (READ_ONLY_ATTR.to_owned(), "true".to_owned()),
            (MODEL_BLOCKS_ATTR.to_owned(), "true".to_owned()),
        ]),
    }
}

#[derive(Default)]
struct OutlinePaths {
    blocks: usize,
    rows: usize,
    cells: usize,
}

fn next_path(counter: &mut usize, prefix: &str) -> DocumentNodeId {
    *counter += 1;
    DocumentNodeId::new(format!("{prefix}[{counter}]"))
}

fn outline_node(
    id: DocumentNodeId,
    kind: NodeKind,
    text: Option<String>,
    children: Vec<ProjectionNode>,
) -> ProjectionNode {
    let digest = text.clone().unwrap_or_else(|| {
        children
            .iter()
            .map(|child| child.hash8.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    });
    ProjectionNode {
        id,
        kind,
        hash8: hash8(&digest),
        text,
        children,
        attrs: BTreeMap::new(),
    }
}

impl OutlinePaths {
    fn block(&mut self, block: &Block) -> ProjectionNode {
        let id = next_path(&mut self.blocks, "block");
        let own = || Some(block.text.clone());
        let (kind, text, children) = match &block.kind {
            BlockKind::Heading { level } => {
                (NodeKind::Heading { level: *level }, own(), Vec::new())
            },
            BlockKind::ListItem { .. } => (NodeKind::ListItem, own(), Vec::new()),
            BlockKind::Image { alt, .. } => (NodeKind::Image, Some(alt.clone()), Vec::new()),
            BlockKind::Table { rows, .. } => (
                NodeKind::Table,
                None,
                rows.iter().map(|row| self.row(row)).collect(),
            ),
            kind if kind.has_text() => (NodeKind::Paragraph, own(), Vec::new()),
            _ => (NodeKind::Paragraph, None, Vec::new()),
        };
        outline_node(id, kind, text, children)
    }

    fn row(&mut self, row: &[RichText]) -> ProjectionNode {
        let id = next_path(&mut self.rows, "row");
        let cells = row.iter().map(|cell| self.cell(cell)).collect();
        outline_node(id, NodeKind::Row, None, cells)
    }

    fn cell(&mut self, cell: &RichText) -> ProjectionNode {
        let id = next_path(&mut self.cells, "cell");
        let blocks: Vec<ProjectionNode> =
            cell.blocks.iter().map(|block| self.block(block)).collect();
        let text = blocks
            .iter()
            .filter_map(|block| block.text.as_deref())
            .collect::<Vec<_>>()
            .join("\n");
        outline_node(id, NodeKind::Cell, Some(text), blocks)
    }
}

impl DocumentCodec for MarkdownCodec {
    fn insert_kinds(&self, _format: DocumentFormat) -> &'static [&'static str] {
        &["text", "pending"]
    }

    fn formats(&self) -> &'static [DocumentFormat] {
        FORMATS
    }

    fn project(&self, bytes: &[u8]) -> Result<Projection, CodecError> {
        let source = decode_utf8(bytes, "markdown")?;
        Ok(Projection {
            format: DocumentFormat::Markdown,
            root: vec![line_body(source, NodeKind::Markdown), outline(source)],
            content_sha256: content_hash(bytes),
        })
    }

    fn apply(
        &self,
        bytes: &[u8],
        base: &Projection,
        ops: &[EditOp],
    ) -> Result<Vec<u8>, CodecError> {
        let current = self.project(bytes)?;
        apply_lines(bytes, base, &current, ops)
    }

    fn preview_html(&self, bytes: &[u8]) -> Result<String, CodecError> {
        let source = decode_utf8(bytes, "markdown")?;
        let mut rendered = String::new();
        pulldown_cmark::html::push_html(&mut rendered, Parser::new_ext(source, options()));
        Ok(ammonia::clean(&rendered))
    }

    fn plain_text(&self, bytes: &[u8]) -> Result<String, CodecError> {
        Ok(decode_utf8(bytes, "markdown")?.to_owned())
    }

    fn instantiate(&self, template: &[u8], params: &TemplateParams) -> Result<Vec<u8>, CodecError> {
        Ok(substitute(decode_utf8(template, "template")?, params).into_bytes())
    }
}
