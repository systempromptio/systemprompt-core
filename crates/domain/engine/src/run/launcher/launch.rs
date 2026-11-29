//! Launching a confined runtime, removing its state when its run ends, and
//! keeping every policy away from the launcher's store and the writer
//! registry.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::environment::sandbox::{self, ConfinedProcess};
use crate::environment::{AbsolutePath, ProcessSpec, ReadScope, SandboxPolicy, host};
use crate::run::start::ProcessConfinement;
use systemprompt_identifiers::ContextId;

use super::{LaunchRefused, Launcher, PROBE, platform, settle};

impl Launcher {
    // Why: Removes the runtime state of a run that has ended: its signed-in
    // instance, its sealed token, its transcript store and its HOME. The
    // launcher's own record stays, for a fork.
    pub fn end(&self, context: &ContextId) -> Result<(), LaunchRefused> {
        match std::fs::remove_dir_all(self.state(context)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(LaunchRefused::Store(error)),
        }
    }

    // Why: Starts `spec` confined by `confinement`, with the probe it verifies
    // itself against and its own state root writable. Refused when a root no
    // longer settles where it is named, when the policy could reach this
    // store, or when the state would lie inside a root the policy grants.
    pub fn launch(
        &self,
        confinement: &ProcessConfinement,
        spec: &ProcessSpec,
    ) -> Result<ConfinedProcess, LaunchRefused> {
        let policy = confinement.policy()?;
        settle::exact(&policy)?;
        self.separate(&policy)?;
        let state = self.state(&confinement.context_id);
        if let Some(runtime) = state.parent() {
            platform::private_dir(runtime).map_err(LaunchRefused::Store)?;
        }
        platform::private_dir(&state).map_err(LaunchRefused::Store)?;
        let state = host::settle(&state);
        if policy
            .writable_roots
            .iter()
            .any(|root| state.starts_with(root.as_path()) || root.as_path().starts_with(&state))
        {
            return Err(LaunchRefused::StateReachable { state });
        }
        let mut launched = policy;
        launched.writable_roots.push(
            AbsolutePath::try_new(state.clone())
                .map_err(|_relative| LaunchRefused::StateReachable { state })?,
        );
        let probe = sandbox::probe_variable(&self.dir.join(PROBE)).map_err(LaunchRefused::Store)?;
        let mut spec = spec.clone();
        spec.env.push(probe);
        sandbox::launch(&launched, &spec).map_err(LaunchRefused::Launch)
    }

    // Why: Refuses a policy whose writable roots, or readable roots when it names
    // them, contain this store or the writer registry, or lie inside either.
    pub fn separate(&self, policy: &SandboxPolicy) -> Result<(), LaunchRefused> {
        let named = match &policy.readable_roots {
            ReadScope::Everything => &[][..],
            ReadScope::Roots(roots) => roots.as_slice(),
        };
        for root in policy.writable_roots.iter().chain(named) {
            let settled = host::settle(root.as_path());
            for guarded in [self.dir.as_path(), self.registry.dir()] {
                if settled.starts_with(guarded) || guarded.starts_with(&settled) {
                    return Err(LaunchRefused::StoreReachable { root: settled });
                }
            }
        }
        Ok(())
    }
}
