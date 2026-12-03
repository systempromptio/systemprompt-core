//! Rendering a thumbnail off the async runtime, through the shared cache.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::ContentHash;
use systemprompt_models::documents::client::ThumbnailSize;

use super::{RenderedThumbnail, ThumbnailCache, ThumbnailRefusal, render_thumbnail};

pub async fn cached_thumbnail<F, Fut, E>(
    cache: &ThumbnailCache,
    hash: &ContentHash,
    size: ThumbnailSize,
    source: F,
) -> Result<Result<Arc<RenderedThumbnail>, ThumbnailRefusal>, E>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<Vec<u8>, E>>,
{
    if let Some(hit) = cache.get(hash, size) {
        return Ok(Ok(hit));
    }
    let bytes = source().await?;
    let rendered = tokio::task::spawn_blocking(move || render_thumbnail(&bytes, size))
        .await
        .unwrap_or(Err(ThumbnailRefusal::Interrupted));
    Ok(rendered.map(|thumbnail| {
        let thumbnail = Arc::new(thumbnail);
        cache.insert(hash, size, Arc::clone(&thumbnail));
        thumbnail
    }))
}
