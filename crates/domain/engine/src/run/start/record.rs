//! What a started session records in its metadata: its mode, where it works,
//! and its sandbox policy with every widening granted on top.
//!
//! A session without a recorded mode was created before modes existed, or
//! through the unconfined entry point, and is `Unrestricted`. A confined
//! session whose record cannot be read is never treated as unconfined: the
//! caller refuses its effects instead.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use crate::environment::{
    ExecutionMode, InstanceSandboxCeiling, SandboxPolicy, SessionSandboxPolicy, WidenPolicyRequest,
    WideningRefused,
};
use crate::store::{Session, SessionId, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionIsolation;

use crate::run::db::Db;
use crate::run::error::EngineError;

const MODE: &str = "mode";
const ISOLATION: &str = "isolation";
const SANDBOX: &str = "sandbox";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SandboxRecord {
    pub(crate) context_id: ContextId,
    pub(crate) initial: SandboxPolicy,
    pub(crate) ceiling: InstanceSandboxCeiling,
    #[serde(default)]
    pub(crate) granted: Vec<WidenPolicyRequest>,
}

impl SandboxRecord {
    pub(crate) fn policy(&self) -> Result<SessionSandboxPolicy, WideningRefused> {
        let mut policy = SessionSandboxPolicy::new(self.context_id.clone(), self.initial.clone());
        for request in &self.granted {
            policy.apply(request, &self.ceiling)?;
        }
        Ok(policy)
    }
}

pub(crate) struct Started {
    pub(crate) mode: ExecutionMode,
    pub(crate) directory: PathBuf,
    pub(crate) isolation: SessionIsolation,
    pub(crate) sandbox: Option<SandboxRecord>,
}

pub(crate) fn mode(session: &Session) -> Result<ExecutionMode, String> {
    session
        .metadata
        .get(MODE)
        .map_or(Ok(ExecutionMode::Unrestricted), |value| {
            serde_json::from_value(value.clone()).map_err(|error| error.to_string())
        })
}

pub(crate) fn isolation(session: &Session) -> Result<SessionIsolation, String> {
    session
        .metadata
        .get(ISOLATION)
        .map_or(Ok(SessionIsolation::None), |value| {
            serde_json::from_value(value.clone()).map_err(|error| error.to_string())
        })
}

pub(crate) fn sandbox(session: &Session) -> Result<SandboxRecord, String> {
    let value = session
        .metadata
        .get(SANDBOX)
        .ok_or_else(|| "the session records no sandbox policy".to_owned())?;
    serde_json::from_value(value.clone()).map_err(|error| error.to_string())
}

pub(crate) async fn write_started(
    db: &Db,
    id: &SessionId,
    started: &Started,
) -> Result<Session, EngineError> {
    let mode = serde_json::to_value(started.mode).map_err(StoreError::from)?;
    let isolation = serde_json::to_value(&started.isolation).map_err(StoreError::from)?;
    let sandbox = started
        .sandbox
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(StoreError::from)?;
    let (key, directory) = (id.clone(), started.directory.clone());
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.directory = directory;
            session.metadata.insert(MODE.to_owned(), mode);
            session.metadata.insert(ISOLATION.to_owned(), isolation);
            if let Some(sandbox) = sandbox {
                session.metadata.insert(SANDBOX.to_owned(), sandbox);
            }
        })
    })
    .await
}

pub(crate) async fn set_sandbox(
    db: &Db,
    id: &SessionId,
    record: &SandboxRecord,
) -> Result<(), EngineError> {
    let value: Value = serde_json::to_value(record).map_err(StoreError::from)?;
    let key = id.clone();
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.metadata.insert(SANDBOX.to_owned(), value);
        })
    })
    .await?;
    Ok(())
}
