//! What a started session records in its metadata: its mode, where it works,
//! the repository it writes in, and its sandbox policy with every widening
//! granted on top.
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
    ExecutionMode, InstanceSandboxCeiling, SandboxPolicy, SessionSandboxPolicy, WidenPolicyRequest,
};
use crate::store::{JsonMap, Session, StoreError};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionIsolation;

use super::confined::ConfinementRefused;

pub(super) const MODE: &str = "mode";
pub(super) const ISOLATION: &str = "isolation";
pub(super) const SANDBOX: &str = "sandbox";
pub(super) const WRITER: &str = "writes_in";
pub(super) const REFUSED: &str = "refused";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SandboxRecord {
    pub(crate) context_id: ContextId,
    pub(crate) initial: SandboxPolicy,
    pub(crate) ceiling: InstanceSandboxCeiling,
    #[serde(default)]
    pub(crate) granted: Vec<WidenPolicyRequest>,
}

impl SandboxRecord {
    // Why: The session's policy with every grant applied. Each grant is admitted
    // by the recorded ceiling and, when the instance's current ceiling is
    // known, by that one too, so a lowered ceiling narrows the session and a
    // raised one never widens what was recorded.
    pub(crate) fn policy(
        &self,
        current: Option<&InstanceSandboxCeiling>,
    ) -> Result<SessionSandboxPolicy, String> {
        self.applied(current, self.granted.len())
    }

    // Why: How many of the recorded grants the process confinement holds. The
    // process must be confined by this session's policy with its first
    // grants applied; the rest take effect at the next relaunch.
    pub(crate) fn in_effect(
        &self,
        confined: &SandboxPolicy,
        current: Option<&InstanceSandboxCeiling>,
    ) -> Result<usize, String> {
        for count in 0..=self.granted.len() {
            if self.applied(current, count)?.current() == confined {
                return Ok(count);
            }
        }
        Err(ConfinementRefused::OtherPolicy.to_string())
    }

    fn applied(
        &self,
        current: Option<&InstanceSandboxCeiling>,
        count: usize,
    ) -> Result<SessionSandboxPolicy, String> {
        let mut policy = SessionSandboxPolicy::new(self.context_id.clone(), self.initial.clone());
        for request in self.granted.iter().take(count) {
            if let Some(ceiling) = current {
                ceiling
                    .admits(&request.widening)
                    .map_err(|error| error.to_string())?;
            }
            policy
                .apply(request, &self.ceiling)
                .map_err(|error| error.to_string())?;
        }
        Ok(policy)
    }
}

pub(crate) struct Started {
    pub(crate) mode: ExecutionMode,
    pub(crate) isolation: SessionIsolation,
    pub(crate) sandbox: Option<SandboxRecord>,
    pub(crate) writer: Option<PathBuf>,
}

impl Started {
    pub(crate) fn metadata(&self) -> Result<JsonMap, StoreError> {
        let mut metadata = JsonMap::new();
        metadata.insert(MODE.to_owned(), serde_json::to_value(self.mode)?);
        metadata.insert(ISOLATION.to_owned(), serde_json::to_value(&self.isolation)?);
        if let Some(sandbox) = &self.sandbox {
            metadata.insert(SANDBOX.to_owned(), serde_json::to_value(sandbox)?);
        }
        if let Some(writer) = &self.writer {
            metadata.insert(WRITER.to_owned(), serde_json::to_value(writer)?);
        }
        Ok(metadata)
    }
}

pub(crate) fn has_mode(session: &Session) -> bool {
    session.metadata.contains_key(MODE) || session.metadata.contains_key(REFUSED)
}

pub(crate) fn mode(session: &Session) -> Result<ExecutionMode, String> {
    if let Some(reason) = session.metadata.get(REFUSED) {
        return Err(format!("the session was refused when it started: {reason}"));
    }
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

pub(crate) fn writer(session: &Session) -> Option<PathBuf> {
    let value = session.metadata.get(WRITER)?;
    serde_json::from_value(value.clone()).ok()
}

// Why: What a child session copies from its parent: the mode, the sandbox
// record and the isolation, so it is confined exactly as the parent is. A
// parent that is refused, or confined without a readable record, makes no
// child. A child does not take the parent's writer slot.
pub(crate) fn inherited(parent: &Session) -> Result<JsonMap, String> {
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
