//! The engine changes a re-launched `remote` role or confined runtime is
//! handed: the session's changes from its latest baseline on, as JSON lines in
//! the one file its launcher writes for it, so the role never reads the record.
//! The decoding is shared with a device loading a session from its record.
//!
//! The flag is taken only when it names that file of the run's data root;
//! the file is read only by [`read_engine_changes`]. [`handed_recorded`]
//! decodes each change into the engine's own, for a resumed role to restore
//! before it re-opens its session. A file that is absent, unreadable or
//! undecodable, or holds no baseline, rebuilds nothing: the role is refused
//! the resume. A session recorded before its record carried a baseline
//! therefore cannot be resumed; its instance ends it as state lost, and its
//! earlier store is not imported (D56).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_engine::store::{Change, Recorded};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{
    ENGINE_CHANGES_FILE, EngineChangedPayload, SessionCustomEvent,
};

use crate::command::usage::UsageError;

const ENGINE_CHANGES_FLAG: &str = "--engine-changes-file";

pub fn handed_engine_changes(path: &Path, data_root: Option<&Path>) -> Result<PathBuf, UsageError> {
    let written = data_root.map(|root| root.join(ENGINE_CHANGES_FILE));
    if written.as_deref() != Some(path) {
        return Err(UsageError::Invalid {
            flag: ENGINE_CHANGES_FLAG,
            value: path.display().to_string(),
            expected: "the engine changes file of the run's data root",
        });
    }
    Ok(path.to_path_buf())
}

pub fn read_engine_changes(path: &Path) -> Result<Vec<EngineChangedPayload>, UsageError> {
    let refused = |expected: &'static str| UsageError::Invalid {
        flag: ENGINE_CHANGES_FLAG,
        value: path.display().to_string(),
        expected,
    };
    let unreadable = |source| UsageError::Unreadable {
        path: path.to_path_buf(),
        source,
    };
    if !std::fs::symlink_metadata(path)
        .map_err(unreadable)?
        .file_type()
        .is_file()
    {
        return Err(refused("a regular file"));
    }
    let text = std::fs::read_to_string(path).map_err(unreadable)?;
    EngineChangedPayload::decode_lines(&text)
        .map_err(|_undecodable| refused("engine changes as JSON lines"))
}

/// Why the changes handed to a resumed role rebuild nothing.
#[derive(Debug, thiserror::Error)]
pub enum RebuildError {
    #[error("no engine changes were handed to the resumed role")]
    NotHanded,
    #[error("the handed engine changes could not be read")]
    Unreadable(#[source] UsageError),
    #[error("the handed engine changes do not start with a baseline")]
    NoBaseline,
    #[error("a handed engine change carries no body")]
    NoBody,
    #[error("a handed engine change could not be decoded")]
    Undecodable(#[source] serde_json::Error),
}

pub fn handed_recorded(path: Option<&Path>) -> Result<Vec<Recorded>, RebuildError> {
    let path = path.ok_or(RebuildError::NotHanded)?;
    let changes = read_engine_changes(path).map_err(RebuildError::Unreadable)?;
    recorded_of(changes)
}

pub(crate) fn recorded_of(
    changes: Vec<EngineChangedPayload>,
) -> Result<Vec<Recorded>, RebuildError> {
    if !changes.first().is_some_and(|change| change.baseline) {
        return Err(RebuildError::NoBaseline);
    }
    changes
        .into_iter()
        .map(|payload| {
            let baseline = payload.baseline;
            Ok(Recorded {
                change: change_of(payload)?,
                baseline,
            })
        })
        .collect()
}

pub(crate) fn change_of(payload: EngineChangedPayload) -> Result<Change, RebuildError> {
    let change = payload.change.ok_or(RebuildError::NoBody)?;
    serde_json::from_value(change).map_err(RebuildError::Undecodable)
}

pub(crate) fn changed_of(event: &AgUiEvent) -> Option<EngineChangedPayload> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let custom = serde_json::to_value(payload)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()?;
    match custom {
        SessionCustomEvent::EngineChanged(changed) => Some(changed),
        _ => None,
    }
}
