//! Thumbnail sizing and kinds.

use systemprompt_models::documents::client::{ThumbnailDimensions, ThumbnailKind, ThumbnailSize};

#[test]
fn fit_keeps_aspect_and_never_upscales() {
    assert_eq!(
        ThumbnailSize::Medium.fit(1024, 512),
        ThumbnailDimensions {
            width: 256,
            height: 128
        }
    );
    assert_eq!(
        ThumbnailSize::Small.fit(100, 400),
        ThumbnailDimensions {
            width: 16,
            height: 64
        }
    );
    assert_eq!(
        ThumbnailSize::Large.fit(40, 30),
        ThumbnailDimensions {
            width: 40,
            height: 30
        }
    );
    assert_eq!(
        ThumbnailSize::Small.fit(10_000, 1),
        ThumbnailDimensions {
            width: 64,
            height: 1
        }
    );
    assert_eq!(
        ThumbnailSize::Small.fit(0, 0),
        ThumbnailDimensions {
            width: 1,
            height: 1
        }
    );
}

#[test]
fn sizes_round_trip() {
    for size in [
        ThumbnailSize::Small,
        ThumbnailSize::Medium,
        ThumbnailSize::Large,
    ] {
        assert_eq!(ThumbnailSize::parse(size.as_str()), Some(size));
    }
    assert_eq!(ThumbnailSize::parse("huge"), None);
}

#[test]
fn kinds_follow_the_mime_type() {
    assert_eq!(ThumbnailKind::from_mime("image/png"), ThumbnailKind::Image);
    assert_eq!(
        ThumbnailKind::from_mime("application/pdf"),
        ThumbnailKind::Pdf
    );
    assert_eq!(
        ThumbnailKind::from_mime("text/markdown; charset=utf-8"),
        ThumbnailKind::Text
    );
    assert_eq!(
        ThumbnailKind::from_mime("text/csv"),
        ThumbnailKind::Spreadsheet
    );
    assert_eq!(
        ThumbnailKind::from_mime(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        ),
        ThumbnailKind::Document
    );
    assert_eq!(
        ThumbnailKind::from_mime("application/zip"),
        ThumbnailKind::Archive
    );
    assert_eq!(
        ThumbnailKind::from_mime("application/octet-stream"),
        ThumbnailKind::Other
    );
}
