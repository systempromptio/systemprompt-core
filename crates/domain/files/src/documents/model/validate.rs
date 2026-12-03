//! Server-side validation of a `RichText` model after a live update.
//!
//! Every update a client sends is applied to the server's own fork of the
//! live document, projected to a [`RichText`], and checked here before it is
//! logged or broadcast: the allowlists of block types, marks and link
//! schemes, the size and nesting limits, block-id uniqueness, and the
//! caller's [`EditLevel`] — a comment-level caller may add or remove comment
//! marks and nothing else.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use super::rich_text::{Block, BlockKind, Mark, MarkKind, RichText};
use super::validate_bounds as bounds;
use super::validate_walk::{check_raw, strip_comments};

/// What a caller may change in a live document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditLevel {
    Edit,
    Comment,
}

/// The bounds a model must stay within.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub blocks: usize,
    pub block_chars: usize,
    pub marks_per_block: usize,
    pub table_cells: usize,
    pub depth: usize,
    pub attr_chars: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            blocks: 20_000,
            block_chars: 100_000,
            marks_per_block: 2_000,
            table_cells: 10_000,
            depth: 4,
            attr_chars: 2_048,
        }
    }
}

/// Why an update was refused; the wire form is the `reason` of
/// `update_rejected`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelRejection {
    #[error("the document has more than {0} blocks")]
    TooManyBlocks(usize),
    #[error("block {block} is longer than the limit")]
    BlockTooLong { block: String },
    #[error("block {block} has too many marks")]
    TooManyMarks { block: String },
    #[error("a table is larger or nested deeper than the limit")]
    TableTooLarge,
    #[error("block id {block:?} is empty or used twice")]
    BadBlockId { block: String },
    #[error("block {block} has an attribute outside its allowed range")]
    BadAttribute { block: String },
    #[error("block {block} has a mark outside its text")]
    MarkOutOfRange { block: String },
    #[error("block {block} has a link whose scheme is not allowed")]
    LinkNotAllowed { block: String },
    #[error("block {block} carries text its type cannot hold")]
    UnexpectedText { block: String },
    #[error("block {block} is native markup a live update may not create or change")]
    RawChanged { block: String },
    #[error("a comment-level caller changed more than comment marks")]
    BeyondCommentLevel,
}

impl ModelRejection {
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::TooManyBlocks(_)
            | Self::BlockTooLong { .. }
            | Self::TooManyMarks { .. }
            | Self::TableTooLarge => "too_large",
            Self::BadBlockId { .. } => "bad_block_id",
            Self::BadAttribute { .. } | Self::UnexpectedText { .. } => "bad_block",
            Self::MarkOutOfRange { .. } | Self::LinkNotAllowed { .. } => "bad_mark",
            Self::RawChanged { .. } => "raw_block_changed",
            Self::BeyondCommentLevel => "beyond_access_level",
        }
    }
}

const LINK_SCHEMES: [&str; 4] = ["https:", "http:", "mailto:", "#"];

pub fn validate(
    before: &RichText,
    next: &RichText,
    level: EditLevel,
    limits: &Limits,
) -> Result<(), ModelRejection> {
    let mut ids = HashSet::new();
    check_blocks(next, limits, 0, &mut ids)?;
    if let Some(settings) = next.document.as_deref()
        && !bounds::settings_ok(settings)
    {
        return Err(ModelRejection::BadAttribute {
            block: "document".to_owned(),
        });
    }
    for part in next.running() {
        check_blocks(part, limits, 1, &mut ids)?;
    }
    check_raw(before, next)?;
    if level == EditLevel::Comment && strip_comments(before) != strip_comments(next) {
        return Err(ModelRejection::BeyondCommentLevel);
    }
    Ok(())
}

fn check_blocks<'a>(
    model: &'a RichText,
    limits: &Limits,
    depth: usize,
    ids: &mut HashSet<&'a str>,
) -> Result<(), ModelRejection> {
    if model.blocks.len() > limits.blocks {
        return Err(ModelRejection::TooManyBlocks(limits.blocks));
    }
    for block in &model.blocks {
        if block.id.is_empty() || block.id.len() > limits.attr_chars || !ids.insert(&block.id) {
            return Err(ModelRejection::BadBlockId {
                block: block.id.clone(),
            });
        }
        check_block(block, limits)?;
        let shape_ok =
            match &block.kind {
                BlockKind::Table { rows, props } => {
                    let cells: usize = rows.iter().map(Vec::len).sum();
                    if depth + 1 > limits.depth || cells > limits.table_cells {
                        return Err(ModelRejection::TableTooLarge);
                    }
                    props.cells.iter().flatten().all(
                        |cell| !matches!(cell.shade.as_deref(), Some(shade) if !is_color(shade)),
                    ) && bounds::table_ok(rows, props)
                },
                BlockKind::SectionBreak { section } => {
                    depth < limits.depth && bounds::section_ok(section)
                },
                BlockKind::Paragraph
                | BlockKind::Heading { .. }
                | BlockKind::ListItem { .. }
                | BlockKind::Quote
                | BlockKind::Code { .. }
                | BlockKind::Image { .. }
                | BlockKind::Callout { .. }
                | BlockKind::Footnote { .. }
                | BlockKind::Divider
                | BlockKind::PageBreak
                | BlockKind::Toc { .. }
                | BlockKind::Raw { .. } => true,
            };
        if !shape_ok {
            return Err(ModelRejection::BadAttribute {
                block: block.id.clone(),
            });
        }
        for nested in block.kind.nested() {
            check_blocks(nested, limits, depth + 1, ids)?;
        }
    }
    Ok(())
}

fn check_block(block: &Block, limits: &Limits) -> Result<(), ModelRejection> {
    let id = || block.id.clone();
    if !block.kind.has_text() && !block.text.is_empty() {
        return Err(ModelRejection::UnexpectedText { block: id() });
    }
    let attrs_ok = match &block.kind {
        BlockKind::Heading { level } => (1..=6).contains(level),
        BlockKind::ListItem { level, .. } => *level <= 8,
        BlockKind::Code { language } => language.as_deref().map_or(0, str::len) <= 64,
        BlockKind::Image {
            blob,
            alt,
            caption,
            width,
            height,
            ..
        } => {
            blob.len() <= limits.attr_chars
                && alt.len() <= limits.attr_chars
                && caption.as_deref().map_or(0, str::len) <= limits.attr_chars
                && bounds::image_ok(blob, *width, *height)
        },
        BlockKind::Raw { source } => source.len() <= limits.block_chars,
        BlockKind::Toc { levels } => (1..=9).contains(levels),
        BlockKind::Paragraph
        | BlockKind::Quote
        | BlockKind::Callout { .. }
        | BlockKind::Footnote { .. }
        | BlockKind::Table { .. }
        | BlockKind::Divider
        | BlockKind::PageBreak
        | BlockKind::SectionBreak { .. } => true,
    };
    if !attrs_ok || !bounds::attrs_ok(&block.attrs) {
        return Err(ModelRejection::BadAttribute { block: id() });
    }
    let len = block.len();
    if len > limits.block_chars {
        return Err(ModelRejection::BlockTooLong { block: id() });
    }
    if block.marks.len() > limits.marks_per_block {
        return Err(ModelRejection::TooManyMarks { block: id() });
    }
    for mark in &block.marks {
        check_mark(block, mark, len, limits)?;
    }
    Ok(())
}

fn check_mark(
    block: &Block,
    mark: &Mark,
    len: usize,
    limits: &Limits,
) -> Result<(), ModelRejection> {
    if mark.start >= mark.end || mark.end > len {
        return Err(ModelRejection::MarkOutOfRange {
            block: block.id.clone(),
        });
    }
    let value = mark.kind.value();
    if value.len() > limits.attr_chars {
        return Err(ModelRejection::BadAttribute {
            block: block.id.clone(),
        });
    }
    let allowed = match &mark.kind {
        MarkKind::Link { href } => is_safe_url(href, &LINK_SCHEMES),
        MarkKind::Color { value } | MarkKind::Highlight { value } => is_color(value),
        MarkKind::Size { value } => value
            .parse::<f32>()
            .is_ok_and(|pt| (1.0..=1638.0).contains(&pt)),
        MarkKind::Field { code } => super::FIELD_CODES.contains(&code.as_str()),
        MarkKind::Font { value } => !value.is_empty() && !value.contains(['<', '>', '"']),
        MarkKind::Mention { .. } => mark.kind.mention_subject().is_some_and(|s| s.is_ok()),
        MarkKind::Bold
        | MarkKind::Italic
        | MarkKind::Underline
        | MarkKind::Strike
        | MarkKind::Code
        | MarkKind::Superscript
        | MarkKind::Subscript
        | MarkKind::Caps
        | MarkKind::Footnote { .. }
        | MarkKind::Comment { .. } => true,
    };
    if allowed {
        Ok(())
    } else if matches!(mark.kind, MarkKind::Link { .. }) {
        Err(ModelRejection::LinkNotAllowed {
            block: block.id.clone(),
        })
    } else {
        Err(ModelRejection::BadAttribute {
            block: block.id.clone(),
        })
    }
}

fn is_safe_url(url: &str, schemes: &[&str]) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    schemes.iter().any(|scheme| lower.starts_with(scheme))
        || lower
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|head| !head.contains(':'))
}

fn is_color(value: &str) -> bool {
    let hex = value.strip_prefix('#').unwrap_or(value);
    matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
        || (!value.is_empty()
            && value.len() <= 32
            && value.chars().all(|c| c.is_ascii_alphabetic()))
}
