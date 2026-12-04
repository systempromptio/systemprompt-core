//! Thumbnail plans, cache keys and refusals.

use systemprompt_documents::thumbnails::{
    THUMBNAIL_SOURCE_LIMIT, ThumbnailPlan, ThumbnailRefusal, plan, requested_size, thumbnail_etag,
};
use systemprompt_identifiers::ContentHash;
use systemprompt_models::documents::client::{ThumbnailKind, ThumbnailSize};

#[test]
fn size_defaults_to_medium_and_refuses_unknown() {
    assert_eq!(requested_size(None), Ok(ThumbnailSize::Medium));
    assert_eq!(requested_size(Some("large")), Ok(ThumbnailSize::Large));
    assert_eq!(
        requested_size(Some("huge")),
        Err(ThumbnailRefusal::UnknownSize {
            size: "huge".to_owned()
        })
    );
}

#[test]
fn raster_images_within_the_limit_answer_an_image() {
    assert_eq!(
        plan("image/png", Some(1024), ThumbnailSize::Small),
        Ok(ThumbnailPlan::Image {
            size: ThumbnailSize::Small
        })
    );
    assert_eq!(
        plan("image/JPEG; q=1", None, ThumbnailSize::Medium),
        Ok(ThumbnailPlan::Image {
            size: ThumbnailSize::Medium
        })
    );
}

#[test]
fn an_oversized_image_is_refused() {
    let over = THUMBNAIL_SOURCE_LIMIT + 1;
    assert_eq!(
        plan("image/webp", Some(over), ThumbnailSize::Large),
        Err(ThumbnailRefusal::SourceTooLarge {
            size: over,
            limit: THUMBNAIL_SOURCE_LIMIT
        })
    );
}

#[test]
fn svg_and_documents_answer_a_typed_placeholder() {
    let Ok(ThumbnailPlan::Placeholder(svg)) = plan("image/svg+xml", Some(10), ThumbnailSize::Small)
    else {
        panic!("svg must be a placeholder");
    };
    assert_eq!(svg.kind, ThumbnailKind::Image);
    let Ok(ThumbnailPlan::Placeholder(pdf)) = plan(
        "application/pdf",
        Some(THUMBNAIL_SOURCE_LIMIT * 4),
        ThumbnailSize::Medium,
    ) else {
        panic!("pdf must be a placeholder");
    };
    assert_eq!(pdf.kind, ThumbnailKind::Pdf);
    assert_eq!(pdf.mime_type, "application/pdf");
}

#[test]
fn cache_keys_name_size_kind_and_content_hash() {
    let hash = ContentHash::new("a".repeat(64));
    let small = thumbnail_etag(
        &hash,
        &ThumbnailPlan::Image {
            size: ThumbnailSize::Small,
        },
    );
    let large = thumbnail_etag(
        &hash,
        &ThumbnailPlan::Image {
            size: ThumbnailSize::Large,
        },
    );
    assert_eq!(small, format!("\"thumb-small-{}\"", "a".repeat(64)));
    assert_ne!(small, large);
    let other = thumbnail_etag(
        &ContentHash::new("b".repeat(64)),
        &ThumbnailPlan::Image {
            size: ThumbnailSize::Small,
        },
    );
    assert_ne!(small, other);
    let Ok(placeholder) = plan("text/plain", None, ThumbnailSize::Small) else {
        panic!("text must plan");
    };
    assert_eq!(
        thumbnail_etag(&hash, &placeholder),
        format!("\"thumb-small-text-{}\"", "a".repeat(64))
    );
}
