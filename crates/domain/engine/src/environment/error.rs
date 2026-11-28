//! Why an effect did not happen.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::sessions::{ModeUnavailable, PolicyWidening};

/// An effect the sandbox policy refused. It names the one addition that
/// would have allowed it, so the session can raise a request to widen its
/// policy (`WidenPolicyRequest`) instead of ending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxDenial {
    pub needed: PolicyWidening,
}

/// The failure of one effect through an [`super::ExecutionEnvironment`].
#[derive(Debug, thiserror::Error)]
pub enum EnvironmentError {
    /// The policy denies the effect.
    #[error("denied by the sandbox policy: {0:?}")]
    Denied(SandboxDenial),
    /// The environment cannot run in this mode here; nothing is substituted.
    #[error("execution mode unavailable: {0:?}")]
    Unavailable(ModeUnavailable),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
