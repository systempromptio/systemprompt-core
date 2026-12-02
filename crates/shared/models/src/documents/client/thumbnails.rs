//! Drive thumbnails: the box a client asks a thumbnail to fit and the typed
//! placeholder the instance answers for a document that has no image.
//!
//! `GET /api/v1/documents/{id}/thumbnail?size=small|medium|large` answers an
//! image document with its image bytes (the `ETag` is the size and the
//! revision's content hash) and every other document with a
//! [`ThumbnailPlaceholder`] as JSON, so a client draws the typed icon.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

pub const THUMBNAIL_SIZE_QUERY: &str = "size";
pub const THUMBNAIL_KIND_HEADER: &str = "x-thumbnail-kind";
pub const THUMBNAIL_EDGE_HEADER: &str = "x-thumbnail-max-edge";

/// The square box a thumbnail fits inside.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThumbnailSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl ThumbnailSize {
    #[must_use]
    pub const fn max_edge(self) -> u32 {
        match self {
            Self::Small => 64,
            Self::Medium => 256,
            Self::Large => 512,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            _ => None,
        }
    }

    #[must_use]
    pub fn fit(self, width: u32, height: u32) -> ThumbnailDimensions {
        let edge = u64::from(self.max_edge());
        let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
        let longest = w.max(h);
        if longest <= edge {
            return ThumbnailDimensions {
                width: width.max(1),
                height: height.max(1),
            };
        }
        let scale = |side: u64| u32::try_from((side * edge).div_ceil(longest).max(1)).unwrap_or(1);
        ThumbnailDimensions {
            width: scale(w),
            height: scale(h),
        }
    }
}

/// The pixel size a source image is drawn at inside a [`ThumbnailSize`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbnailDimensions {
    pub width: u32,
    pub height: u32,
}

/// What a document is drawn as when it has no image thumbnail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThumbnailKind {
    Image,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Text,
    Archive,
    Audio,
    Video,
    Other,
}

impl ThumbnailKind {
    #[must_use]
    pub fn from_mime(mime: &str) -> Self {
        let mime = mime
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let (top, sub) = mime.split_once('/').unwrap_or((mime.as_str(), ""));
        match (top, sub) {
            ("image", _) => Self::Image,
            ("audio", _) => Self::Audio,
            ("video", _) => Self::Video,
            (_, "pdf") => Self::Pdf,
            ("text", "csv") => Self::Spreadsheet,
            ("text", _) | (_, "json" | "xml" | "markdown") => Self::Text,
            (_, sub) if sub.contains("spreadsheet") || sub.contains("excel") => Self::Spreadsheet,
            (_, sub) if sub.contains("presentation") || sub.contains("powerpoint") => {
                Self::Presentation
            },
            (_, sub)
                if sub.contains("wordprocessing")
                    || sub.contains("msword")
                    || sub.contains("opendocument.text") =>
            {
                Self::Document
            },
            (_, "zip" | "gzip" | "x-tar" | "x-7z-compressed" | "vnd.rar") => Self::Archive,
            _ => Self::Other,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Document => "document",
            Self::Spreadsheet => "spreadsheet",
            Self::Presentation => "presentation",
            Self::Text => "text",
            Self::Archive => "archive",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Other => "other",
        }
    }
}

/// The answer for a document without an image thumbnail: what to draw instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbnailPlaceholder {
    pub kind: ThumbnailKind,
    pub mime_type: String,
    pub size: ThumbnailSize,
}
