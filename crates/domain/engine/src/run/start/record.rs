//! What a started session records in its metadata: its mode, where it works,
//! whether it writes, the repository its writer slot is in and the process
//! holding that slot, and a copy of its launcher's sandbox record.
//!
//! The sandbox record here is the confined runtime's copy, kept for display
//! and refreshed from the launcher's statement at every launch. The runtime
//! can write its own store, so nothing a launcher decides is read back from
//! this copy: the launcher's own store is the authority (`run::launcher`).
//!
//! A session with no recorded mode was made by the unconfined entry point
//! (`Engine::create`) or before modes existed, and is `Unrestricted`.
//! `Engine::start` writes the mode in the same store operation that creates
//! the session, and a child session copies its parent's record when it is
//! created, so no started session and no child of one is ever without it. A
//! session whose start failed and could not be discarded is marked refused
//! and runs nothing. A confined session whose record cannot be read is never
//! treated as unconfined: the caller refuses its effects instead.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use crate::environment::{
    ExecutionMode, InstanceSandboxCeiling, SandboxPolicy, WidenPolicyRequest,
};
use crate::store::StoreError;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContextId;
use systemprompt_models::session::{JsonMap, Session};
use systemprompt_models::sessions::SessionIsolation;

use super::confined::ProcessConfinement;

pub(super) const MODE: &str = "mode";
pub(super) const ISOLATION: &str = "isolation";
pub(super) const SANDBOX: &str = "sandbox";
pub(super) const WRITER: &str = "writes_in";
pub(super) const REFUSED: &str = "refused";
pub(super) const WRITES: &str = "writes";
pub(super) const HOLDER: &str = "writer_holder";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SandboxRecord {
    pub(crate) context_id: ContextId,
    pub(crate) initial: SandboxPolicy,
    pub(crate) ceiling: InstanceSandboxCeiling,
    #[serde(default)]
    pub(crate) granted: Vec<WidenPolicyRequest>,
}

impl SandboxRecord {
    pub(crate) fn of(confinement: &ProcessConfinement) -> Self {
        Self {
            context_id: confinement.context_id.clone(),
            initial: confinement.initial.clone(),
            ceiling: confinement.ceiling.clone(),
            granted: confinement.granted.clone(),
        }
    }
}

pub(crate) struct Started {
    pub(crate) mode: ExecutionMode,
    pub(crate) isolation: SessionIsolation,
    pub(crate) sandbox: Option<SandboxRecord>,
    pub(crate) writes: bool,
    pub(crate) writer: Option<PathBuf>,
    pub(crate) holder: Option<String>,
}

impl Started {
    pub(crate) fn metadata(&self) -> Result<JsonMap, StoreError> {
        let mut metadata = JsonMap::new();
        metadata.insert(MODE.to_owned(), serde_json::to_value(self.mode)?);
        metadata.insert(ISOLATION.to_owned(), serde_json::to_value(&self.isolation)?);
        if let Some(sandbox) = &self.sandbox {
            metadata.insert(SANDBOX.to_owned(), serde_json::to_value(sandbox)?);
        }
        if self.writes {
            metadata.insert(WRITES.to_owned(), serde_json::Value::Bool(true));
        }
        if let Some(writer) = &self.writer {
            metadata.insert(WRITER.to_owned(), serde_json::to_value(writer)?);
        }
        if let Some(holder) = &self.holder {
            metadata.insert(HOLDER.to_owned(), serde_json::Value::String(holder.clone()));
        }
        Ok(metadata)
    }
}

/// Why a session's start record cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    #[error("the session was refused when it started: {reason}")]
    Refused { reason: String },
    #[error("the session's {key} is not readable")]
    Unreadable {
        key: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("the session records no sandbox policy")]
    NoSandbox,
    #[error("a child of a confined session has no sandbox record of its own")]
    NoChildRecord,
}

fn read<T: serde::de::DeserializeOwned>(
    session: &Session,
    key: &'static str,
) -> Option<Result<T, RecordError>> {
    let value = session.metadata.get(key)?;
    Some(
        serde_json::from_value(value.clone())
            .map_err(|source| RecordError::Unreadable { key, source }),
    )
}

pub(crate) fn has_mode(session: &Session) -> bool {
    session.metadata.contains_key(MODE) || session.metadata.contains_key(REFUSED)
}

pub(crate) fn mode(session: &Session) -> Result<ExecutionMode, RecordError> {
    if let Some(reason) = session.metadata.get(REFUSED) {
        let reason = reason
            .as_str()
            .map_or_else(|| reason.to_string(), str::to_owned);
        return Err(RecordError::Refused { reason });
    }
    read(session, MODE).unwrap_or(Ok(ExecutionMode::Unrestricted))
}

pub(crate) fn isolation(session: &Session) -> Result<SessionIsolation, RecordError> {
    read(session, ISOLATION).unwrap_or(Ok(SessionIsolation::None))
}

pub(crate) fn sandbox(session: &Session) -> Result<SandboxRecord, RecordError> {
    read(session, SANDBOX).unwrap_or(Err(RecordError::NoSandbox))
}

pub(crate) fn writer(session: &Session) -> Option<PathBuf> {
    let value = session.metadata.get(WRITER)?;
    serde_json::from_value(value.clone()).ok()
}

// Why: A session that said it writes, or holds a writer slot; it re-enters the
// second-writer rule at every prompt.
pub(crate) fn writes(session: &Session) -> bool {
    session.metadata.get(WRITES) == Some(&serde_json::Value::Bool(true))
        || session.metadata.contains_key(WRITER)
}

pub(crate) fn holder(session: &Session) -> Option<&str> {
    session.metadata.get(HOLDER)?.as_str()
}

// Why: What a child session copies from its parent: the mode, the sandbox
// record and the isolation, so it is confined exactly as the parent is. A
// parent that is refused, or confined without a readable record, makes no
// child. A child does not take the parent's writer slot.
pub(crate) fn inherited(parent: &Session) -> Result<JsonMap, RecordError> {
    let mode = mode(parent)?;
    let mut metadata = JsonMap::new();
    if mode != ExecutionMode::Unrestricted {
        sandbox(parent)?;
    }
    isolation(parent)?;
    for key in [MODE, ISOLATION, SANDBOX] {
        if let Some(value) = parent.metadata.get(key) {
            metadata.insert(key.to_owned(), value.clone());
        }
    }
    Ok(metadata)
}
