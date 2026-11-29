//! The store writes of a session's start record: its working copy once
//! made, its refusal, its grants and its writer slot. Each is one store
//! update, read and written in the same transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use crate::environment::{InstanceSandboxCeiling, WidenPolicyRequest};
use crate::store::{Session, SessionId, StoreError};
use serde_json::Value;
use systemprompt_models::sessions::SessionIsolation;

use super::record::{self, ISOLATION, REFUSED, SANDBOX, SandboxRecord, WRITER};
use crate::run::db::Db;
use crate::run::error::EngineError;
use crate::run::inner::Inner;

pub(super) async fn working_copy(
    db: &Db,
    id: &SessionId,
    directory: PathBuf,
    isolation: &SessionIsolation,
) -> Result<Session, EngineError> {
    let value = serde_json::to_value(isolation).map_err(StoreError::from)?;
    let key = id.clone();
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.directory = directory;
            session.metadata.insert(ISOLATION.to_owned(), value);
        })
    })
    .await
}

pub(super) async fn refuse(db: &Db, id: &SessionId, reason: &str) -> Result<(), EngineError> {
    let (key, reason) = (id.clone(), Value::String(reason.to_owned()));
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.metadata.insert(REFUSED.to_owned(), reason);
            session.metadata.remove(WRITER);
        })
    })
    .await?;
    Ok(())
}

pub(super) async fn release_writer(db: &Db, id: &SessionId) -> Result<(), EngineError> {
    let key = id.clone();
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.metadata.remove(WRITER);
        })
    })
    .await?;
    Ok(())
}

// Why: Adds an approved widening to the session's record in one store update,
// so two grants made at once are both kept. The grant must apply over every
// grant already recorded, within the recorded ceiling and the current one.
pub(crate) async fn grant(
    db: &Db,
    id: &SessionId,
    request: WidenPolicyRequest,
    current: Option<InstanceSandboxCeiling>,
) -> Result<Result<SandboxRecord, String>, EngineError> {
    let key = id.clone();
    db.run(move |store| {
        let mut outcome = Err("the session was not updated".to_owned());
        store.update_session(&key, |session| {
            outcome = add_grant(session, request, current.as_ref());
        })?;
        Ok(outcome)
    })
    .await
}

fn add_grant(
    session: &mut Session,
    request: WidenPolicyRequest,
    current: Option<&InstanceSandboxCeiling>,
) -> Result<SandboxRecord, String> {
    let mut stored = record::sandbox(session)?;
    if !stored
        .granted
        .iter()
        .any(|granted| granted.widening == request.widening)
    {
        stored.granted.push(request);
    }
    stored.policy(current)?;
    let value = serde_json::to_value(&stored).map_err(|error| error.to_string())?;
    session.metadata.insert(SANDBOX.to_owned(), value);
    Ok(stored)
}

// Why: The live writing sessions of a repository, read from the store so they
// survive a restart: every session not archived, not refused, whose record
// says it writes in the repository's own directory.
pub(super) async fn writers(
    inner: &Inner,
    repository: &Path,
) -> Result<Vec<SessionId>, EngineError> {
    let repository = repository.to_path_buf();
    inner
        .db
        .run(move |store| {
            let mut writing = Vec::new();
            for project in store.list_projects()? {
                for session in store.root_sessions(&project.id, false)? {
                    let refused = session.metadata.contains_key(REFUSED);
                    if !refused && record::writer(&session).as_deref() == Some(repository.as_path())
                    {
                        writing.push(session.id);
                    }
                }
            }
            Ok(writing)
        })
        .await
}
