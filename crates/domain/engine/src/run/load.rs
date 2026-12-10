//! Loading a session whose content the working copy does not hold yet.
//!
//! A host that restores only the rows of its earlier sessions at start (the
//! store marks each such root index-only) sets a [`SessionLoader`] that reads
//! a root's whole content from where it is recorded. Every engine operation
//! that reads or writes a session's content first calls [`ensure`]: for a
//! session whose root is index-only it awaits the loader, restores what it
//! returns and clears the mark. One load runs per root at a time; a caller
//! that arrives while it runs waits for it and finds the root loaded. A load
//! that fails keeps the mark and fails the operation with
//! `EngineError::NotLoaded`, so a later call tries again. Writer slots left
//! by a stopped process in the loaded session are given up, as at start.
//!
//! A runtime handed its whole session (a `Remote` role, a confined runtime)
//! sets no loader and marks nothing, so this costs it one lookup.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};

use crate::run::error::EngineError;
use crate::run::inner::Inner;
use crate::run::start::reconcile;
use crate::store::{Recorded, SessionId};

/// Why a session's content could not be read from its record.
pub type LoadFailed = Box<dyn StdError + Send + Sync>;

/// Reads the recorded changes of one root session, from a baseline of it
/// on, so the engine can restore its content. Set with
/// `Engine::set_loader`; the engine holds it as `dyn SessionLoader` so each
/// host supplies its own.
#[async_trait::async_trait]
pub trait SessionLoader: Send + Sync {
    async fn load(&self, root: &SessionId) -> Result<Vec<Recorded>, LoadFailed>;
}

#[derive(Default)]
pub(crate) struct Loading {
    loader: RwLock<Option<Arc<dyn SessionLoader>>>,
    flights: Mutex<HashMap<SessionId, Arc<tokio::sync::Mutex<()>>>>,
}

impl Loading {
    pub(crate) fn set(&self, loader: Option<Arc<dyn SessionLoader>>) {
        *self.loader.write() = loader;
    }

    fn loader(&self) -> Option<Arc<dyn SessionLoader>> {
        self.loader.read().clone()
    }

    fn flight(&self, root: &SessionId) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(self.flights.lock().entry(root.clone()).or_default())
    }

    fn landed(&self, root: &SessionId) {
        self.flights.lock().remove(root);
    }
}

pub(crate) async fn ensure(
    inner: &Arc<Inner>,
    loading: &Loading,
    id: &SessionId,
) -> Result<(), EngineError> {
    let Some(root) = inner.store.root_of(id) else {
        return Ok(());
    };
    if !inner.store.is_index_only(&root) {
        return Ok(());
    }
    let flight = loading.flight(&root);
    let held = flight.lock().await;
    let loaded = load(inner, loading, &root).await;
    drop(held);
    loading.landed(&root);
    loaded
}

async fn load(inner: &Arc<Inner>, loading: &Loading, root: &SessionId) -> Result<(), EngineError> {
    if !inner.store.is_index_only(root) {
        return Ok(());
    }
    let not_loaded = |source: LoadFailed| EngineError::NotLoaded {
        id: root.clone(),
        source,
    };
    let loader = loading
        .loader()
        .ok_or_else(|| not_loaded("no loader is set for sessions held as rows only".into()))?;
    let recorded = loader.load(root).await.map_err(not_loaded)?;
    let store = inner.store.clone();
    let key = root.clone();
    tokio::task::spawn_blocking(move || {
        store.restore_recorded(recorded);
        store.clear_index_only(&key);
    })
    .await
    .map_err(EngineError::Task)?;
    reconcile::sweep(inner).await;
    tracing::info!(session = %root, "a session held as rows only was loaded from its record");
    Ok(())
}
