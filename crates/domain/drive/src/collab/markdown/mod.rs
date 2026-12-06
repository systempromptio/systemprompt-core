//! A live text document written as Markdown in core's dialect.
//!
//! [`write()`] answers the Markdown a live checkpoint of the same document
//! lands: core degrades what Markdown cannot hold (colours and highlights
//! are dropped, page and section breaks and a table of contents become a
//! divider, a table loses its widths, styling and merges, an image its size
//! and wrap) and writes the rest, so a native client shows the document's
//! Markdown byte for byte as the server will store it. Blocks are separated
//! by a blank line and consecutive list items by a newline; headings,
//! fenced code with its language, quotes, task lists, GFM tables whose first
//! row is the header, images with their caption, alerts (callouts),
//! footnotes and native markup are written as core writes them, and the
//! marks bold, italic, strike, code, underline and links likewise. A block
//! whose kind it cannot read is refused with [`MarkdownRefusal`], never
//! dropped. Front matter, mentions, footnote references, superscript and
//! subscript are not in the live model, so they are not written.
//! `systemprompt-files-integration-tests` pins this writer to core's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod inline;
mod write;

use systemprompt_identifiers::DocumentNodeId;

pub use write::write;

/// Why a live document cannot be written as Markdown.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MarkdownRefusal {
    #[error("block {block} holds {what}, which Markdown cannot hold")]
    Unsupported {
        block: DocumentNodeId,
        what: &'static str,
    },
}
