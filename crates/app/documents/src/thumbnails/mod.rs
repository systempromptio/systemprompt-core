//! Drive thumbnails: which answer a document gets, its cache key and the
//! limits a source must meet.
//!
//! A raster image (PNG, JPEG, GIF, WebP) up to [`THUMBNAIL_SOURCE_LIMIT`]
//! bytes is answered with its own bytes and the box to draw it in; SVG is
//! drawn as a placeholder because it can carry script. Every other document
//! answers a typed [`ThumbnailPlaceholder`]. The `ETag` names the size and
//! the revision's content hash, so a new revision is a new thumbnail.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContentHash;
use systemprompt_models::documents::client::{ThumbnailKind, ThumbnailPlaceholder, ThumbnailSize};

pub const THUMBNAIL_SOURCE_LIMIT: u64 = 16 * 1024 * 1024;
pub const THUMBNAIL_CACHE_CONTROL: &str = "private, max-age=300, must-revalidate";
pub const RASTER_MIME_TYPES: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/jpg",
    "image/gif",
    "image/webp",
];

/// Why a thumbnail request is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ThumbnailRefusal {
    #[error("thumbnail size `{0}` is not one of small, medium or large")]
    UnknownSize(String),
    #[error("the image is {size} bytes; thumbnails are made from images up to {limit} bytes")]
    SourceTooLarge { size: u64, limit: u64 },
}

/// What a thumbnail request is answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailPlan {
    Image { size: ThumbnailSize },
    Placeholder(ThumbnailPlaceholder),
}

pub fn requested_size(raw: Option<&str>) -> Result<ThumbnailSize, ThumbnailRefusal> {
    raw.map_or(Ok(ThumbnailSize::default()), |raw| {
        ThumbnailSize::parse(raw).ok_or_else(|| ThumbnailRefusal::UnknownSize(raw.to_owned()))
    })
}

#[must_use]
pub fn is_raster(mime: &str) -> bool {
    let mime = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    RASTER_MIME_TYPES.contains(&mime.as_str())
}

pub fn plan(
    mime: &str,
    source_bytes: Option<u64>,
    size: ThumbnailSize,
) -> Result<ThumbnailPlan, ThumbnailRefusal> {
    if !is_raster(mime) {
        return Ok(ThumbnailPlan::Placeholder(ThumbnailPlaceholder {
            kind: ThumbnailKind::from_mime(mime),
            mime_type: mime.to_owned(),
            size,
        }));
    }
    match source_bytes {
        Some(bytes) if bytes > THUMBNAIL_SOURCE_LIMIT => Err(ThumbnailRefusal::SourceTooLarge {
            size: bytes,
            limit: THUMBNAIL_SOURCE_LIMIT,
        }),
        _ => Ok(ThumbnailPlan::Image { size }),
    }
}

#[must_use]
pub fn thumbnail_etag(hash: &ContentHash, plan: &ThumbnailPlan) -> String {
    match plan {
        ThumbnailPlan::Image { size } => format!("\"thumb-{}-{}\"", size.as_str(), hash.as_str()),
        ThumbnailPlan::Placeholder(placeholder) => format!(
            "\"thumb-{}-{}-{}\"",
            placeholder.size.as_str(),
            placeholder.kind.as_str(),
            hash.as_str()
        ),
    }
}
