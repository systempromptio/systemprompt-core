//! The process-wide cache of rendered thumbnails, keyed by content hash and
//! size.
//!
//! A revision's bytes never change under its hash, so an entry is never stale;
//! the cache only bounds its memory, evicting the oldest entries first.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use systemprompt_identifiers::ContentHash;
use systemprompt_models::documents::client::ThumbnailSize;

use super::render::RenderedThumbnail;

pub const THUMBNAIL_CACHE_BUDGET: usize = 32 * 1024 * 1024;

type ThumbnailKey = (String, ThumbnailSize);

/// Rendered thumbnails held in memory under a byte budget.
#[derive(Debug)]
pub struct ThumbnailCache {
    budget: usize,
    state: Mutex<CacheState>,
}

#[derive(Debug, Default)]
struct CacheState {
    entries: HashMap<ThumbnailKey, Arc<RenderedThumbnail>>,
    order: VecDeque<ThumbnailKey>,
    bytes: usize,
}

impl ThumbnailCache {
    #[must_use]
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            state: Mutex::new(CacheState::default()),
        }
    }

    pub fn shared() -> &'static Self {
        static SHARED: OnceLock<ThumbnailCache> = OnceLock::new();
        SHARED.get_or_init(|| Self::new(THUMBNAIL_CACHE_BUDGET))
    }

    pub fn get(&self, hash: &ContentHash, size: ThumbnailSize) -> Option<Arc<RenderedThumbnail>> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state
            .entries
            .get(&(hash.as_str().to_owned(), size))
            .cloned()
    }

    pub fn insert(
        &self,
        hash: &ContentHash,
        size: ThumbnailSize,
        thumbnail: Arc<RenderedThumbnail>,
    ) {
        let cost = thumbnail.png.len();
        if cost > self.budget {
            return;
        }
        let key = (hash.as_str().to_owned(), size);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.entries.contains_key(&key) {
            return;
        }
        while state.bytes + cost > self.budget {
            let Some(oldest) = state.order.pop_front() else {
                break;
            };
            if let Some(evicted) = state.entries.remove(&oldest) {
                state.bytes -= evicted.png.len();
            }
        }
        state.bytes += cost;
        state.order.push_back(key.clone());
        state.entries.insert(key, thumbnail);
    }

    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
