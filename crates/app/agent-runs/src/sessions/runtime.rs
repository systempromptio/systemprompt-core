//! [`SessionRuntime`]: how control reaches a session the instance runs.
//!
//! A `Remote` session has no device to queue control for: its runtime runs
//! on the instance. The member that runs it provides a [`DynSessionRuntime`];
//! the session service hands it the owner's steering and cancel, and every
//! decision the approval store recorded for that session. A node that
//! provides none refuses control for instance sessions with
//! [`super::SessionsError::RuntimeUnavailable`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::DeviceControl;
use systemprompt_traits::BoxedSource;

/// Why the runtime did not take a command.
#[derive(Debug, thiserror::Error)]
pub enum SessionRuntimeError {
    /// The session is not running under this runtime.
    #[error("session {0} is not running")]
    NotRunning(ContextId),
    #[error("the runtime failed to take the command")]
    Failed(#[source] BoxedSource),
}

/// Takes control for a session the instance runs. `sent_by` is the owner
/// who sent it, absent for a decision no person made (a timeout).
///
/// Held as `Arc<dyn SessionRuntime>`, so it uses `#[async_trait]`.
#[async_trait::async_trait]
pub trait SessionRuntime: Send + Sync {
    async fn deliver(
        &self,
        context_id: &ContextId,
        command: DeviceControl,
        sent_by: Option<&UserId>,
    ) -> Result<(), SessionRuntimeError>;
}

pub type DynSessionRuntime = Arc<dyn SessionRuntime>;
