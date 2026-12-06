//! The services-bundle operation the kernel seals and confers.
//!
//! [`ServicesRefreshAuthority`] is built by the runtime from the kernel's own
//! sealed seeds (the boot context with its profile and secrets, the database,
//! the cache epochs, the background tasks, the shutdown request) and the
//! inventory publisher a member provided, and is sealed into the kernel state
//! under the `services-refresh` conferral row. Its holder reads two
//! operations and nothing else: [`ServicesRefreshAuthority::refresh`] re-runs
//! the fetch-verify-compose-reconcile pipeline, and
//! [`ServicesRefreshAuthority::status`] reports what the instance serves. No
//! field is reachable and no constructor is public, so the holder cannot read
//! the values the operations run over or build a second authority.
//!
//! Two refreshes must not fetch at once: the authority holds one
//! [`RefreshLock`] and a second caller is refused with
//! [`ServicesRefreshError::Busy`] rather than queued behind a multi-megabyte
//! download. A restart is honoured only when the caller asks for it and the
//! composition changed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod pipeline;
mod views;

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_identifiers::UserId;
use systemprompt_loader::{BootContext, BundleError, ConfigLoadError};
use systemprompt_provider_contracts::Dependencies;
use systemprompt_traits::{BackgroundTasks, CacheEpochs, DynInventoryPublisher};

pub use self::views::{
    ProvenanceView, ServicesRefreshResponse, ServicesStatusResponse, SourceView, build_status,
    composed_hash_of, provenance_view, served_provenance, source_views,
};
use crate::context::ShutdownRequest;
use crate::error::{RuntimeError, RuntimeResult};

/// Single-flight guard around the fetch-verify-compose pipeline.
///
/// Held for the whole refresh, so a caller that cannot take it is told the
/// refresh is already running instead of waiting on the lock.
#[derive(Debug, Clone, Default)]
pub struct RefreshLock(Arc<tokio::sync::Mutex<()>>);

impl RefreshLock {
    pub fn try_acquire(&self) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        Arc::clone(&self.0).try_lock_owned().ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartOnChange {
    Never,
    Requested,
}

#[derive(Debug, thiserror::Error)]
pub enum ServicesRefreshError {
    #[error("a services refresh is already running")]
    Busy,
    #[error("the services sources did not resolve")]
    Resolve(#[source] BundleError),
    #[error("the record of held-back sources cannot be read")]
    Refusals(#[source] BundleError),
    #[error("recomposed services config is invalid")]
    RecomposedConfig(#[source] ConfigLoadError),
    #[error("services reconcile failed")]
    Reconcile(#[source] RuntimeError),
}

/// The sealed services-bundle operation: refresh and status, over values its
/// holder never reads.
pub struct ServicesRefreshAuthority {
    boot: BootContext,
    database: DbPool,
    epochs: CacheEpochs,
    tasks: BackgroundTasks,
    shutdown: ShutdownRequest,
    inventory: Option<DynInventoryPublisher>,
    lock: RefreshLock,
}

impl ServicesRefreshAuthority {
    pub(crate) fn from_state(state: &Dependencies) -> RuntimeResult<Self> {
        Ok(Self {
            boot: state.get::<BootContext>()?.clone(),
            database: Arc::clone(state.get::<DbPool>()?),
            epochs: state.get::<CacheEpochs>()?.clone(),
            tasks: state.get::<BackgroundTasks>()?.clone(),
            shutdown: state.get::<ShutdownRequest>()?.clone(),
            inventory: state.find::<DynInventoryPublisher>().cloned(),
            lock: RefreshLock::default(),
        })
    }

    pub async fn refresh(
        &self,
        actor: &UserId,
        restart: RestartOnChange,
    ) -> Result<ServicesRefreshResponse, ServicesRefreshError> {
        let _guard = self.lock.try_acquire().ok_or(ServicesRefreshError::Busy)?;
        pipeline::run(self, actor, restart).await
    }

    pub fn status(&self) -> Result<ServicesStatusResponse, ServicesRefreshError> {
        views::status(&self.boot)
    }
}

impl std::fmt::Debug for ServicesRefreshAuthority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServicesRefreshAuthority")
            .finish_non_exhaustive()
    }
}
