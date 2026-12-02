//! The plain typed text document a view draws.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentNodeId, UserId};

/// A text document as read: its top-level blocks in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveDocument {
    pub blocks: Vec<LiveBlock>,
}

/// One block: its stable id, its kind, its inline runs and, for a table, its
/// rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveBlock {
    pub id: DocumentNodeId,
    pub kind: LiveBlockKind,
    pub runs: Vec<LiveRun>,
    pub table: Option<LiveTable>,
}

impl LiveBlock {
    #[must_use]
    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.runs.iter().map(|run| run.text.chars().count()).sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|run| run.text.is_empty())
    }
}

/// What a block is. A kind the editor does not model reads as [`Self::Opaque`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveBlockKind {
    Paragraph,
    Heading {
        level: u8,
    },
    ListItem {
        level: u8,
        ordered: bool,
        checked: Option<bool>,
    },
    Quote,
    Code {
        language: Option<String>,
    },
    Divider,
    PageBreak,
    Table,
    Opaque(LiveOpaque),
}

impl LiveBlockKind {
    #[must_use]
    pub const fn holds_text(&self) -> bool {
        matches!(
            self,
            Self::Paragraph
                | Self::Heading { .. }
                | Self::ListItem { .. }
                | Self::Quote
                | Self::Code { .. }
        )
    }
}

/// A block owned by the server, kept with the kind JSON exactly as it was
/// spelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveOpaque {
    pub kind_json: String,
    pub label: OpaqueLabel,
}

/// What an opaque block shows instead of its content; the words are the view's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpaqueLabel {
    Table {
        rows: usize,
    },
    Image {
        alt: Option<String>,
        blob: Option<String>,
    },
    Other,
}

/// A stretch of text carrying one set of marks; a newline is a hard break.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveRun {
    pub text: String,
    pub marks: LiveMarks,
}

/// The marks the editor models (`model.js` `MARK_KEYS`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveMarks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub comment: Option<String>,
}

/// The name of one mark, as the text stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiveMarkKey {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Link,
    Color,
    Highlight,
    Comment,
}

impl LiveMarkKey {
    pub const ALL: [Self; 9] = [
        Self::Bold,
        Self::Italic,
        Self::Underline,
        Self::Strike,
        Self::Code,
        Self::Link,
        Self::Color,
        Self::Highlight,
        Self::Comment,
    ];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Underline => "underline",
            Self::Strike => "strike",
            Self::Code => "code",
            Self::Link => "link",
            Self::Color => "color",
            Self::Highlight => "highlight",
            Self::Comment => "comment",
        }
    }
}

/// One mark with its value: a flag, a link's href, a colour or a comment
/// thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveMark {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Link(String),
    Color(String),
    Highlight(String),
    Comment(String),
}

impl LiveMark {
    #[must_use]
    pub const fn key(&self) -> LiveMarkKey {
        match self {
            Self::Bold => LiveMarkKey::Bold,
            Self::Italic => LiveMarkKey::Italic,
            Self::Underline => LiveMarkKey::Underline,
            Self::Strike => LiveMarkKey::Strike,
            Self::Code => LiveMarkKey::Code,
            Self::Link(_) => LiveMarkKey::Link,
            Self::Color(_) => LiveMarkKey::Color,
            Self::Highlight(_) => LiveMarkKey::Highlight,
            Self::Comment(_) => LiveMarkKey::Comment,
        }
    }

    #[must_use]
    pub fn value(&self) -> Option<&str> {
        match self {
            Self::Link(value)
            | Self::Color(value)
            | Self::Highlight(value)
            | Self::Comment(value) => Some(value),
            _ => None,
        }
    }
}

/// A table block's geometry and cells (`table-model.js`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveTable {
    pub header_rows: u32,
    pub style: Option<String>,
    pub columns_pt: Vec<Option<u32>>,
    pub rows: Vec<LiveRow>,
}

/// One table row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRow {
    pub id: DocumentNodeId,
    pub cells: Vec<LiveCell>,
}

/// One table cell: its spans, its styling and the blocks it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCell {
    pub id: DocumentNodeId,
    pub colspan: u32,
    pub rowspan: u32,
    pub shade: Option<String>,
    pub align: Option<String>,
    pub valign: Option<String>,
    pub blocks: Vec<LiveBlock>,
}

/// A person named in the text, written as core's mention token
/// `@[label](user:id)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveMention {
    pub user_id: UserId,
    pub label: String,
}
