//! Which record holds each engine session: one file per root session in the
//! device's records directory, `<engine session>.context`, holding the
//! context id of its record on the instance. An attach reuses the record a
//! file names, so a session keeps one record across restarts; the index of
//! the device's sessions writes a file for each root it restores that has
//! none, so a later attach reuses the record instead of opening a second.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_engine::store::SessionId;
use systemprompt_identifiers::ContextId;

use super::error::DeviceSessionError;

fn path_of(dir: &Path, session: &SessionId) -> PathBuf {
    dir.join(format!("{}.context", session.as_str()))
}

fn failed(path: &Path) -> impl Fn(std::io::Error) -> DeviceSessionError + '_ {
    move |source| DeviceSessionError::RecordId {
        path: path.to_path_buf(),
        source,
    }
}

pub(super) async fn held_id(
    dir: &Path,
    session: &SessionId,
) -> Result<Option<ContextId>, DeviceSessionError> {
    let path = path_of(dir, session);
    match tokio::fs::read_to_string(&path).await {
        Ok(held) => Ok(ContextId::try_new(held.trim().to_owned()).ok()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(failed(&path)(source)),
    }
}

pub(super) async fn keep_id(
    dir: &Path,
    session: &SessionId,
    context_id: &ContextId,
) -> Result<(), DeviceSessionError> {
    let path = path_of(dir, session);
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(failed(&path))?;
    tokio::fs::write(&path, context_id.as_str())
        .await
        .map_err(failed(&path))
}

pub(super) async fn record_id(
    dir: &Path,
    session: &SessionId,
) -> Result<ContextId, DeviceSessionError> {
    if let Some(context_id) = held_id(dir, session).await? {
        return Ok(context_id);
    }
    let context_id = ContextId::generate();
    keep_id(dir, session, &context_id).await?;
    Ok(context_id)
}
