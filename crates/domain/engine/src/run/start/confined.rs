//! The confinement of this process, as its launcher states it and the
//! kernel confirms it.
//!
//! A confined session's engine runs inside a process its launcher already
//! started in the sandbox, so its tools, language servers, MCP servers, git
//! and every child are bounded by the operating system. The launcher, which
//! runs outside the sandbox and owns the session's authoritative record,
//! states the launch this process serves: its context, the session's initial
//! policy, the instance's current ceiling and every widening it recorded.
//! The engine accepts that statement only when the kernel confirms the
//! process is confined at least as narrowly as the policy it names
//! (`sandbox::verify`), and never builds a sandbox environment in a process
//! that is not.
//!
//! The running sandbox cannot be widened from inside. A widening approved in
//! the session is recorded by the launcher and takes effect when it
//! relaunches the session's runtime with the wider policy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::environment::sandbox::{self, Unverified};
use crate::environment::{
    EnvironmentPolicy, InstanceSandboxCeiling, NetworkPolicy, ProcessLimits, ReadScope,
    SandboxEnvironment, SandboxPolicy, SessionSandboxPolicy, WidenPolicyRequest,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContextId;

/// What the launcher confined this process with.
///
/// The launch's context, the session's initial policy, the instance's
/// ceiling as it stands now, and the widenings the launcher recorded, in
/// order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessConfinement {
    pub context_id: ContextId,
    pub initial: SandboxPolicy,
    pub ceiling: InstanceSandboxCeiling,
    #[serde(default)]
    pub granted: Vec<WidenPolicyRequest>,
}

impl ProcessConfinement {
    // Why: The policy the process is confined by: the initial one with every
    // recorded widening applied within the ceiling.
    pub fn policy(&self) -> Result<SandboxPolicy, ConfinementRefused> {
        let mut policy = SessionSandboxPolicy::new(self.context_id.clone(), self.initial.clone());
        for request in &self.granted {
            policy
                .apply(request, &self.ceiling)
                .map_err(|_refused| ConfinementRefused::OtherPolicy)?;
        }
        Ok(policy.current().clone())
    }
}

/// Why a confined session cannot start or run in this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum ConfinementRefused {
    #[error("this process was not started inside the sandbox")]
    ProcessNotConfined,
    #[error("the kernel does not confirm this process is confined: {0}")]
    Unverified(Unverified),
    #[error("the launcher has not stated the policy this process is confined by")]
    NotDeclared,
    #[error("this process is confined by a policy other than the session's")]
    OtherPolicy,
    #[error("the session belongs to another launch than the one this process serves")]
    OtherLaunch,
    #[error("this process already stated a different confinement")]
    AlreadyDeclared,
    #[error("a Remote session runs only in the instance's remote role, never in a local engine")]
    RemoteRole,
    #[error(
        "a confined session never makes its own working copy inside the sandbox; its launcher \
         refuses a second sandboxed writer of the repository before it confines the runtime"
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
        let policy = confinement.policy()?;
        if SandboxEnvironment::inside(policy.clone()).is_err() {
            return Err(ConfinementRefused::ProcessNotConfined);
        }
        sandbox::verify(&policy).map_err(ConfinementRefused::Unverified)?;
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
    // there is none. The kernel confirmed the statement when it was declared
    // and a confinement cannot be lifted from inside; the hint is checked
    // again on every call.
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
        Ok((environment(confinement.policy()?)?, confinement))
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
