//! The device's [`SessionLoader`]: a session held as rows only is loaded from
//! its record on the instance (its engine changes from the latest baseline
//! on) followed by the events of its journal the instance has not
//! acknowledged, so a change made before a restart and not yet uploaded is
//! not lost. The record is the one the session's record file names.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use systemprompt_engine::run::publish::{DynIngest, IngestError, Journal, PublishError};
use systemprompt_engine::run::{LoadFailed, SessionLoader};
use systemprompt_engine::store::{Recorded, SessionId};

use super::error::DeviceSessionError;
use super::records::held_id;
use crate::command::RebuildError;
use crate::command::engine_changes::{changed_of, recorded_of};

/// Why a session held as rows only could not be loaded on this device.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("session {0} names no record on this device")]
    NoRecord(SessionId),
    #[error("the session's record file could not be read")]
    Records(#[source] DeviceSessionError),
    #[error("the session's record could not be read from the instance")]
    Read(#[source] IngestError),
    #[error("the session's journal could not be read")]
    Journal(#[source] PublishError),
    #[error("the session could not be rebuilt from its record")]
    Rebuild(#[source] RebuildError),
}

pub(super) struct DeviceLoader {
    pub(super) ingest: DynIngest,
    pub(super) records: PathBuf,
    pub(super) journal: PathBuf,
}

impl DeviceLoader {
    async fn recorded(&self, root: &SessionId) -> Result<Vec<Recorded>, LoadError> {
        let context_id = held_id(&self.records, root)
            .await
            .map_err(LoadError::Records)?
            .ok_or_else(|| LoadError::NoRecord(root.clone()))?;
        let mut changes = self
            .ingest
            .engine_changes(&context_id)
            .await
            .map_err(LoadError::Read)?
            .changes;
        let tail = Journal::pending_in(&self.journal, &context_id)
            .await
            .map_err(LoadError::Journal)?;
        changes.extend(tail.iter().filter_map(|event| changed_of(&event.event)));
        recorded_of(changes).map_err(LoadError::Rebuild)
    }
}

#[async_trait::async_trait]
impl SessionLoader for DeviceLoader {
    async fn load(&self, root: &SessionId) -> Result<Vec<Recorded>, LoadFailed> {
        Ok(self.recorded(root).await?)
    }
}
