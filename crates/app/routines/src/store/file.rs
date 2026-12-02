//! [`FileStorage`]: the local store kept in one JSON file beside the host's other local state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::{RoutineStorage, StoredRoutines};
use crate::RoutinesError;

pub const STORE_FILE: &str = "routines.json";

/// A store kept in one JSON file, written whole to a sibling file and renamed
/// over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStorage {
    path: PathBuf,
}

impl FileStorage {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn in_dir(dir: &Path) -> Self {
        Self::new(dir.join(STORE_FILE))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl RoutineStorage for FileStorage {
    fn load(&self) -> Result<StoredRoutines, RoutinesError> {
        match fs::read_to_string(&self.path) {
            Ok(json) => Ok(serde_json::from_str(&json)?),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(StoredRoutines::default()),
            Err(error) => Err(error.into()),
        }
    }

    fn save(&self, state: &StoredRoutines) -> Result<(), RoutinesError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(state)?;
        let staged = self.path.with_extension("json.next");
        fs::write(&staged, json)?;
        fs::rename(&staged, &self.path)?;
        Ok(())
    }
}
