//! Where the local store is persisted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Mutex, PoisonError};

use super::StoredRoutines;
use crate::RoutinesError;

/// Reads and writes the whole local store at once.
pub trait RoutineStorage {
    fn load(&self) -> Result<StoredRoutines, RoutinesError>;
    fn save(&self, state: &StoredRoutines) -> Result<(), RoutinesError>;
}

/// A store kept in memory as its JSON, so every save is a real round trip.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    json: Mutex<Option<String>>,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

impl RoutineStorage for MemoryStorage {
    fn load(&self) -> Result<StoredRoutines, RoutinesError> {
        let held = self.json.lock().unwrap_or_else(PoisonError::into_inner);
        match held.as_deref() {
            Some(json) => Ok(serde_json::from_str(json)?),
            None => Ok(StoredRoutines::default()),
        }
    }

    fn save(&self, state: &StoredRoutines) -> Result<(), RoutinesError> {
        let json = serde_json::to_string(state)?;
        *self.json.lock().unwrap_or_else(PoisonError::into_inner) = Some(json);
        Ok(())
    }
}
