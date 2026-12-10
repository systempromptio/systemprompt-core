//! The engine changes a confined runtime reports, kept by its launcher.
//!
//! The runtime writes its session's committed changes on its output as the
//! `remote` role does (`engine_record`). The launcher keeps them in memory
//! from the latest baseline on, dropping what it held at each baseline the
//! runtime writes (one at every launch, and after a lagged feed), and hands
//! them to the next launch as the one file of the runtime's data root it
//! writes (`ENGINE_CHANGES_FILE`). What the runtime reports rebuilds only
//! the session's content: the relaunched engine rewrites the session's mode
//! and sandbox record from the launcher's statement after it restored them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;
use systemprompt_models::sessions::{ENGINE_CHANGES_FILE, EngineChangedPayload, RemoteRoleLine};

use crate::command::engine_changes::changed_of;

const EVENT_LINE: &str = "event";

#[derive(Debug, Default)]
pub(super) struct Kept {
    changes: Vec<EngineChangedPayload>,
}

impl Kept {
    // JSON: one line of the runtime's output; true when it carried an engine
    // change, which is kept.
    pub(super) fn take(&mut self, value: &Value) -> bool {
        if value.get("line").and_then(Value::as_str) != Some(EVENT_LINE) {
            return false;
        }
        let Ok(RemoteRoleLine::Event { event }) = serde_json::from_value(value.clone()) else {
            return false;
        };
        let Some(changed) = changed_of(&event) else {
            return false;
        };
        if changed.baseline {
            self.changes.clear();
        }
        self.changes.push(changed);
        true
    }

    pub(super) fn handed(&self, state: &Path) -> Option<PathBuf> {
        self.hand(state).unwrap_or_else(|error| {
            tracing::warn!(%error, "the runtime's engine changes were not handed");
            None
        })
    }

    fn hand(&self, state: &Path) -> io::Result<Option<PathBuf>> {
        if !self.changes.first().is_some_and(|change| change.baseline) {
            return Ok(None);
        }
        let path = state.join(ENGINE_CHANGES_FILE);
        let encoded =
            EngineChangedPayload::encode_lines(&self.changes).map_err(io::Error::other)?;
        std::fs::write(&path, encoded)?;
        Ok(Some(path))
    }
}
