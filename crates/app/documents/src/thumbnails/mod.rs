//! Drive thumbnails: which answer a document gets, its cache key and the
//! limits a source must meet.
//!
//! A raster image (PNG, JPEG, GIF, WebP) up to
//! [`THUMBNAIL_SOURCE_LIMIT`](crate::thumbnails::THUMBNAIL_SOURCE_LIMIT)
//! bytes is decoded under limits, downscaled to fit its size (never
//! upscaled; an animated image answers its first frame) and served as PNG,
//! the one format a client must decode; SVG is
//! drawn as a placeholder because it can carry script. Every other document
//! answers a typed
//! [`ThumbnailPlaceholder`](systemprompt_models::documents::client::ThumbnailPlaceholder).
//! The `ETag` names the size and
//! the revision's content hash, so a new revision is a new thumbnail.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod cache;
mod render;
#[cfg(feature = "http")]
mod serve;

pub use cache::{THUMBNAIL_CACHE_BUDGET, ThumbnailCache};
pub use render::{
    RenderedThumbnail, THUMBNAIL_CONTENT_TYPE, THUMBNAIL_DECODE_ALLOC_LIMIT,
    THUMBNAIL_SOURCE_EDGE_LIMIT, render_thumbnail,
};
#[cfg(feature = "http")]
pub use serve::cached_thumbnail;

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
    #[error("thumbnail size `{size}` is not one of small, medium or large")]
    UnknownSize { size: String },
    #[error("the image is {size} bytes; thumbnails are made from images up to {limit} bytes")]
    SourceTooLarge { size: u64, limit: u64 },
    #[error(
        "the image is {width}x{height}; thumbnails are made from images up to {limit} pixels on each edge"
    )]
    SourceDimensionsTooLarge { width: u32, height: u32, limit: u32 },
    #[error("decoding the image needs more than {limit} bytes")]
    DecodeBudgetExceeded { limit: u64 },
    #[error("the image is not a PNG, JPEG, GIF or WebP that decodes")]
    Undecodable,
    #[error("the thumbnail could not be encoded")]
    Encode,
    #[error("the thumbnail render did not finish")]
    Interrupted,
}

/// What a thumbnail request is answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailPlan {
    Image { size: ThumbnailSize },
    Placeholder(ThumbnailPlaceholder),
}

pub fn requested_size(raw: Option<&str>) -> Result<ThumbnailSize, ThumbnailRefusal> {
    raw.map_or_else(
        || Ok(ThumbnailSize::default()),
        |raw| {
            ThumbnailSize::parse(raw).ok_or_else(|| ThumbnailRefusal::UnknownSize {
                size: raw.to_owned(),
            })
        },
    )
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
