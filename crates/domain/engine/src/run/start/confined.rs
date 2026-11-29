//! The confinement of this process, as the launcher that confined it
//! states it.
//!
//! A confined session's engine runs inside a process the launcher already
//! started in the sandbox, so its tools, language servers, MCP servers, git
//! and every child are bounded by the operating system. The launcher tells
//! the engine which policy it confined the process with and the instance's
//! current ceiling; the engine accepts that only when the sandbox confirms
//! this process is confined, and never builds a sandbox environment in a
//! process that is not.
//!
//! The running sandbox cannot be widened from inside. A widening approved in
//! the session is recorded and takes effect when the launcher relaunches the
//! session's runtime with the wider policy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::environment::{
    EnvironmentPolicy, InstanceSandboxCeiling, NetworkPolicy, ProcessLimits, ReadScope,
    SandboxEnvironment, SandboxPolicy,
};
use parking_lot::RwLock;

/// What the launcher confined this process with: the policy, and the
/// instance's ceiling as it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessConfinement {
    pub policy: SandboxPolicy,
    pub ceiling: InstanceSandboxCeiling,
}

/// Why a confined session cannot start or run in this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum ConfinementRefused {
    #[error("this process was not started inside the sandbox")]
    ProcessNotConfined,
    #[error("the launcher has not stated the policy this process is confined by")]
    NotDeclared,
    #[error("this process is confined by a policy other than the session's")]
    OtherPolicy,
    #[error("this process already stated a different confinement")]
    AlreadyDeclared,
    #[error("a Remote session runs only in the instance's remote role, never in a local engine")]
    RemoteRole,
    #[error(
        "a confined session's own working copy is made by its launcher before the runtime is \
         confined"
    )]
    WorkingCopy,
}

#[derive(Debug, Default)]
pub(crate) struct Confined(RwLock<Option<ProcessConfinement>>);

impl Confined {
    pub(crate) fn declare(
        &self,
        confinement: ProcessConfinement,
    ) -> Result<(), ConfinementRefused> {
        if SandboxEnvironment::inside(confinement.policy.clone()).is_err() {
            return Err(ConfinementRefused::ProcessNotConfined);
        }
        let mut slot = self.0.write();
        if slot
            .as_ref()
            .is_some_and(|declared| declared != &confinement)
        {
            return Err(ConfinementRefused::AlreadyDeclared);
        }
        *slot = Some(confinement);
        drop(slot);
        Ok(())
    }

    // Why: The environment of this confined process and what confines it, or why
    // there is none. Checked again on every call: a process the sandbox no
    // longer reports as confined gets no sandbox environment.
    pub(crate) fn environment(
        &self,
    ) -> Result<(SandboxEnvironment, ProcessConfinement), ConfinementRefused> {
        let declared = self.0.read().clone();
        let environment = |policy: SandboxPolicy| {
            SandboxEnvironment::inside(policy).map_err(|error| {
                tracing::debug!(error = %error, "this process is not confined");
                ConfinementRefused::ProcessNotConfined
            })
        };
        let Some(confinement) = declared else {
            environment(nothing())?;
            return Err(ConfinementRefused::NotDeclared);
        };
        Ok((environment(confinement.policy.clone())?, confinement))
    }
}

// Why: only asks the sandbox whether this process is confined; the policy
// grants nothing and builds no environment that is used.
fn nothing() -> SandboxPolicy {
    SandboxPolicy {
        writable_roots: Vec::new(),
        readable_roots: ReadScope::Roots(Vec::new()),
        network: NetworkPolicy::None,
        process: ProcessLimits::default(),
        environment: EnvironmentPolicy::default(),
    }
}
