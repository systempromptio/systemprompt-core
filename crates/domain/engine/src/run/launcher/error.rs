//! Why the launcher refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use crate::environment::{EnvironmentError, Exceeds, WideningRefused};
use crate::run::start::ConfinementRefused;
use systemprompt_identifiers::ContextId;

/// Why the launcher refused.
#[derive(Debug, thiserror::Error)]
pub enum LaunchRefused {
    #[error("the launcher's record could not be read or written")]
    Store(#[source] std::io::Error),
    #[error("the launcher has no record of context {context}")]
    Unknown { context: ContextId },
    #[error("the launcher's record of context {context} does not decode")]
    Unreadable {
        context: ContextId,
        #[source]
        source: serde_json::Error,
    },
    #[error("the launcher's record of context {context} names another context")]
    OtherContext { context: ContextId },
    #[error("the launcher already has a record of context {context}")]
    Exists { context: ContextId },
    #[error(
        "the policy reaches {}, where the launcher keeps its record",
        root.display()
    )]
    StoreReachable { root: PathBuf },
    #[error("the widening exceeds the instance's current ceiling")]
    Exceeds(#[from] Exceeds),
    #[error("the widening does not apply to this session's policy")]
    Widening(#[from] WideningRefused),
    #[error("the recorded widenings do not apply")]
    Confinement(#[from] ConfinementRefused),
    #[error("the workspace is not an absolute path")]
    RelativeWorkspace,
    #[error("the workspace {} cannot be settled", path.display())]
    Workspace {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{} resolves elsewhere than it did when it was checked", root.display())]
    Moved { root: PathBuf },
    #[error("the launcher's record of context {context} is not the policy this launch starts from")]
    RecordChanged { context: ContextId },
    #[error(
        "another sandboxed run already writes in {}; a second one is refused",
        repository.display()
    )]
    SecondWriter { repository: PathBuf },
    #[error("the runtime's state {} would lie inside a root the policy grants", state.display())]
    StateReachable { state: PathBuf },
    #[error("the confined runtime could not be launched")]
    Launch(#[source] EnvironmentError),
}
