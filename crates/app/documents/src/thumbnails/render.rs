//! Downscaling a raster source into the PNG a thumbnail is served as.
//!
//! The source is sniffed rather than trusted by its MIME type, its header is
//! read before any pixel is decoded, and the decoder runs under dimension and
//! allocation limits, so a hostile file is a typed refusal and never an
//! allocation the server cannot afford. Animated GIF and WebP answer their
//! first frame. The image is never upscaled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageError, ImageFormat, ImageReader, Limits};
use systemprompt_models::documents::client::{ThumbnailDimensions, ThumbnailSize};

use super::ThumbnailRefusal;

pub const THUMBNAIL_CONTENT_TYPE: &str = "image/png";
pub const THUMBNAIL_SOURCE_EDGE_LIMIT: u32 = 8192;
pub const THUMBNAIL_DECODE_ALLOC_LIMIT: u64 = 256 * 1024 * 1024;

/// A downscaled thumbnail, PNG encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedThumbnail {
    pub png: Vec<u8>,
    pub dimensions: ThumbnailDimensions,
}

pub fn render_thumbnail(
    source: &[u8],
    size: ThumbnailSize,
) -> Result<RenderedThumbnail, ThumbnailRefusal> {
    let format = sniff(source)?;
    let (width, height) = reader(source, format)
        .into_dimensions()
        .map_err(|error| refusal(&error))?;
    check_dimensions(width, height)?;
    let mut reader = reader(source, format);
    reader.limits(decode_limits());
    let decoded = reader.decode().map_err(|error| refusal(&error))?;
    let dimensions = size.fit(decoded.width(), decoded.height());
    let flat = if decoded.color().has_alpha() {
        DynamicImage::ImageRgba8(decoded.into_rgba8())
    } else {
        DynamicImage::ImageRgb8(decoded.into_rgb8())
    };
    let scaled = if (flat.width(), flat.height()) == (dimensions.width, dimensions.height) {
        flat
    } else {
        flat.resize_exact(dimensions.width, dimensions.height, FilterType::Lanczos3)
    };
    let mut png = Vec::new();
    scaled
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|_encode| ThumbnailRefusal::Encode)?;
    Ok(RenderedThumbnail { png, dimensions })
}

fn reader(source: &[u8], format: ImageFormat) -> ImageReader<Cursor<&[u8]>> {
    ImageReader::with_format(Cursor::new(source), format)
}

fn sniff(source: &[u8]) -> Result<ImageFormat, ThumbnailRefusal> {
    match image::guess_format(source) {
        Ok(
            format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP),
        ) => Ok(format),
        _ => Err(ThumbnailRefusal::Undecodable),
    }
}

fn check_dimensions(width: u32, height: u32) -> Result<(), ThumbnailRefusal> {
    let pixels = u64::from(width) * u64::from(height) * 4;
    if width > THUMBNAIL_SOURCE_EDGE_LIMIT
        || height > THUMBNAIL_SOURCE_EDGE_LIMIT
        || pixels > THUMBNAIL_DECODE_ALLOC_LIMIT
    {
        return Err(ThumbnailRefusal::SourceDimensionsTooLarge {
            width,
            height,
            limit: THUMBNAIL_SOURCE_EDGE_LIMIT,
        });
    }
    Ok(())
}

fn decode_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(THUMBNAIL_SOURCE_EDGE_LIMIT);
    limits.max_image_height = Some(THUMBNAIL_SOURCE_EDGE_LIMIT);
    limits.max_alloc = Some(THUMBNAIL_DECODE_ALLOC_LIMIT);
    limits
}

const fn refusal(error: &ImageError) -> ThumbnailRefusal {
    match error {
        ImageError::Limits(_) => ThumbnailRefusal::DecodeBudgetExceeded {
            limit: THUMBNAIL_DECODE_ALLOC_LIMIT,
        },
        _ => ThumbnailRefusal::Undecodable,
    }
}
