//! The engine changes a re-launched `remote` role is handed: the session's
//! changes from its latest baseline on, as JSON lines in the one file the
//! instance's launcher writes for it, so the role never reads the record.
//!
//! The flag is taken only when it names that file of the run's data root;
//! the file is read only by [`read_engine_changes`], which nothing calls yet.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_models::sessions::{ENGINE_CHANGES_FILE, EngineChangedPayload};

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
