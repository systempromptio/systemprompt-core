//! Cache-control constants and `ETag` computation/matching for static file
//! responses.
//!
//! Assets are classified by URL shape, not by how they were built, so
//! `/css/content.css` and `/css/content.4f3a9c1e.css` reach the same handler.
//! A URL whose query carries `v=<content hash>` is versioned the same way.
//! Only a name or version carrying a content hash may be answered with the
//! `immutable` directive, because a client that believes that promise will not
//! revalidate for the lifetime of the `max-age`, leaving the `ETag` computed
//! here unreachable.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use std::hash::{Hash, Hasher};
use std::path::Path;
use systemprompt_models::api::ApiError;

use crate::error::ApiHttpError;

pub const CACHE_STATIC_ASSET: &str = "public, max-age=31536000, immutable";
pub const CACHE_STATIC_ASSET_REVALIDATE: &str = "public, max-age=0, must-revalidate";
pub const CACHE_HTML: &str = "no-cache";
pub const CACHE_METADATA: &str = "public, max-age=3600";

const CONTENT_HASH_MIN_LEN: usize = 8;
const CONTENT_HASH_MAX_LEN: usize = 32;

pub fn asset_cache_policy(path: &Path, query: Option<&str>) -> &'static str {
    let hashed = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(has_content_hash_segment)
        || query.is_some_and(has_content_hash_version);

    if hashed {
        CACHE_STATIC_ASSET
    } else {
        CACHE_STATIC_ASSET_REVALIDATE
    }
}

fn has_content_hash_version(query: &str) -> bool {
    query
        .split('&')
        .filter_map(|pair| pair.strip_prefix("v="))
        .any(is_content_hash)
}

fn has_content_hash_segment(file_name: &str) -> bool {
    let segments: Vec<&str> = file_name.split(['.', '-']).collect();
    let Some(interior) = segments.get(1..segments.len().saturating_sub(1)) else {
        return false;
    };
    interior.iter().copied().any(is_content_hash)
}

fn is_content_hash(segment: &str) -> bool {
    if !(CONTENT_HASH_MIN_LEN..=CONTENT_HASH_MAX_LEN).contains(&segment.len())
        || !segment.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return false;
    }
    let all_hex = segment.chars().all(|c| c.is_ascii_hexdigit());
    let mixed = segment.chars().any(|c| c.is_ascii_digit())
        && segment.chars().any(|c| c.is_ascii_alphabetic());
    all_hex || mixed
}

pub fn compute_etag(content: &[u8]) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    format!("\"{}\"", hasher.finish())
}

pub(super) fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    let Some(value) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let opaque = |tag: &str| tag.trim().trim_start_matches("W/").to_owned();
    let current = opaque(etag);
    value
        .split(',')
        .any(|candidate| candidate.trim() == "*" || opaque(candidate) == current)
}

pub(super) fn if_range_holds(headers: &HeaderMap, etag: Option<&str>) -> bool {
    let Some(value) = headers.get(header::IF_RANGE).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let value = value.trim();
    etag.is_some_and(|etag| !etag.starts_with("W/") && !value.starts_with("W/") && value == etag)
}

pub(super) fn not_modified_response(etag: &str, cache_control: &str) -> axum::response::Response {
    (
        StatusCode::NOT_MODIFIED,
        [
            (header::ETAG, etag.to_owned()),
            (header::CACHE_CONTROL, cache_control.to_owned()),
        ],
    )
        .into_response()
}

fn serve_file_response(
    content: Vec<u8>,
    content_type: String,
    cache_control: &str,
    etag: String,
) -> axum::response::Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, cache_control.to_owned()),
            (header::ETAG, etag),
        ],
        content,
    )
        .into_response()
}

pub(super) async fn serve_cached_file(
    file_path: &Path,
    headers: &HeaderMap,
    content_type: &str,
    cache_control: &str,
) -> axum::response::Response {
    match tokio::fs::read(file_path).await {
        Ok(content) => {
            let etag = compute_etag(&content);
            if etag_matches(headers, &etag) {
                return not_modified_response(&etag, cache_control);
            }
            serve_file_response(content, content_type.to_owned(), cache_control, etag)
        },
        Err(e) => ApiHttpError::from(ApiError::internal("Error reading file", e)).into_response(),
    }
}
