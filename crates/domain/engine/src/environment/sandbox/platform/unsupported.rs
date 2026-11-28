//! Systems without a sandbox backend: `Sandboxed` is refused here with its
//! reason, and nothing presents itself as confined.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::sessions::ModeUnavailable;

use super::ConfinedProcess;
use crate::environment::contract::ProcessSpec;
use crate::environment::error::EnvironmentError;
use crate::environment::policy::SandboxPolicy;

pub(in crate::environment::sandbox) const fn probe() -> Result<(), ModeUnavailable> {
    Err(ModeUnavailable::NoSandboxBackend)
}

pub(in crate::environment::sandbox) const fn is_confined() -> bool {
    false
}

pub(in crate::environment::sandbox) const fn launch(
    _policy: &SandboxPolicy,
    _spec: &ProcessSpec,
) -> Result<ConfinedProcess, EnvironmentError> {
    Err(EnvironmentError::Unavailable(
        ModeUnavailable::NoSandboxBackend,
    ))
}
