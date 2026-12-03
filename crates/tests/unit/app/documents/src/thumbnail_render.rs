//! Thumbnail rendering over fixture images made in the test, and its cache.

use std::io::Cursor;
use std::sync::Arc;

use image::codecs::gif::GifEncoder;
use image::codecs::webp::WebPEncoder;
use image::{Delay, DynamicImage, Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use systemprompt_documents::thumbnails::{
    RenderedThumbnail, THUMBNAIL_SOURCE_EDGE_LIMIT, ThumbnailCache, ThumbnailRefusal,
    render_thumbnail,
};
use systemprompt_identifiers::ContentHash;
use systemprompt_models::documents::client::{ThumbnailDimensions, ThumbnailSize};

fn encoded(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .expect("fixture encodes");
    bytes
}

fn gradient(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 128])
    }))
}

fn decoded(thumbnail: &RenderedThumbnail) -> DynamicImage {
    assert_eq!(
        image::guess_format(&thumbnail.png).expect("format"),
        ImageFormat::Png
    );
    image::load_from_memory_with_format(&thumbnail.png, ImageFormat::Png).expect("png decodes")
}

#[test]
fn a_large_png_is_downscaled_to_the_box_keeping_its_aspect() {
    let source = encoded(&gradient(1000, 500), ImageFormat::Png);
    let thumbnail = render_thumbnail(&source, ThumbnailSize::Small).expect("renders");
    assert_eq!(
        thumbnail.dimensions,
        ThumbnailDimensions {
            width: 64,
            height: 32
        }
    );
    let image = decoded(&thumbnail);
    assert_eq!((image.width(), image.height()), (64, 32));
    assert!(thumbnail.png.len() < source.len());
}

#[test]
fn a_small_image_is_never_upscaled() {
    let source = encoded(&gradient(10, 6), ImageFormat::Png);
    let thumbnail = render_thumbnail(&source, ThumbnailSize::Large).expect("renders");
    assert_eq!(
        (decoded(&thumbnail).width(), decoded(&thumbnail).height()),
        (10, 6)
    );
}

#[test]
fn jpeg_is_served_as_png() {
    let source = encoded(&gradient(600, 900), ImageFormat::Jpeg);
    let thumbnail = render_thumbnail(&source, ThumbnailSize::Medium).expect("renders");
    let image = decoded(&thumbnail);
    assert_eq!((image.width(), image.height()), (171, 256));
}

#[test]
fn transparency_survives_the_downscale() {
    let source = DynamicImage::ImageRgba8(RgbaImage::from_pixel(300, 300, Rgba([10, 20, 30, 0])));
    let thumbnail = render_thumbnail(&encoded(&source, ImageFormat::Png), ThumbnailSize::Small)
        .expect("renders");
    let image = decoded(&thumbnail).to_rgba8();
    assert_eq!(image.get_pixel(5, 5)[3], 0);
}

#[test]
fn webp_renders() {
    let source = RgbaImage::from_pixel(200, 100, Rgba([0, 200, 0, 255]));
    let mut bytes = Vec::new();
    WebPEncoder::new_lossless(&mut bytes)
        .encode(source.as_raw(), 200, 100, image::ExtendedColorType::Rgba8)
        .expect("webp encodes");
    let thumbnail = render_thumbnail(&bytes, ThumbnailSize::Small).expect("renders");
    assert_eq!(
        thumbnail.dimensions,
        ThumbnailDimensions {
            width: 64,
            height: 32
        }
    );
}

#[test]
fn an_animated_gif_answers_its_first_frame() {
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        for colour in [[255, 0, 0, 255], [0, 0, 255, 255]] {
            let frame = Frame::from_parts(
                RgbaImage::from_pixel(100, 100, Rgba(colour)),
                0,
                0,
                Delay::from_numer_denom_ms(100, 1),
            );
            encoder.encode_frame(frame).expect("frame encodes");
        }
    }
    let thumbnail = render_thumbnail(&bytes, ThumbnailSize::Small).expect("renders");
    let pixel = *decoded(&thumbnail).to_rgba8().get_pixel(32, 32);
    assert!(
        pixel[0] > 200 && pixel[2] < 50,
        "first frame is red: {pixel:?}"
    );
}

#[test]
fn bytes_that_are_not_an_image_are_refused() {
    assert_eq!(
        render_thumbnail(b"not an image at all", ThumbnailSize::Small),
        Err(ThumbnailRefusal::Undecodable)
    );
    let mut truncated = encoded(&gradient(50, 50), ImageFormat::Png);
    truncated.truncate(60);
    assert_eq!(
        render_thumbnail(&truncated, ThumbnailSize::Small),
        Err(ThumbnailRefusal::Undecodable)
    );
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn a_header_claiming_huge_dimensions_is_refused_before_decoding() {
    let mut png = encoded(&gradient(1, 1), ImageFormat::Png);
    let width = THUMBNAIL_SOURCE_EDGE_LIMIT + 1;
    png[16..20].copy_from_slice(&width.to_be_bytes());
    let crc = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    assert_eq!(
        render_thumbnail(&png, ThumbnailSize::Small),
        Err(ThumbnailRefusal::SourceDimensionsTooLarge {
            width,
            height: 1,
            limit: THUMBNAIL_SOURCE_EDGE_LIMIT
        })
    );
}

fn entry(len: usize) -> Arc<RenderedThumbnail> {
    Arc::new(RenderedThumbnail {
        png: vec![0; len],
        dimensions: ThumbnailDimensions {
            width: 1,
            height: 1,
        },
    })
}

#[test]
fn the_cache_keys_by_hash_and_size_and_evicts_oldest_over_budget() {
    let cache = ThumbnailCache::new(100);
    let (a, b) = (
        ContentHash::new("a".repeat(64)),
        ContentHash::new("b".repeat(64)),
    );
    cache.insert(&a, ThumbnailSize::Small, entry(40));
    assert!(cache.get(&a, ThumbnailSize::Small).is_some());
    assert!(cache.get(&a, ThumbnailSize::Large).is_none());
    cache.insert(&a, ThumbnailSize::Large, entry(40));
    cache.insert(&b, ThumbnailSize::Small, entry(40));
    assert!(cache.get(&a, ThumbnailSize::Small).is_none());
    assert!(cache.get(&a, ThumbnailSize::Large).is_some());
    assert!(cache.get(&b, ThumbnailSize::Small).is_some());
    cache.insert(&b, ThumbnailSize::Large, entry(101));
    assert_eq!(cache.len(), 2);
}
