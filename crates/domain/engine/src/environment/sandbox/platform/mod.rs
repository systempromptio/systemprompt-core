//! The sandbox backend for the system being built. Linux has one (Landlock
//! for files, user, network and mount namespaces for everything else); every
//! other system refuses with `NoSandboxBackend`, so a missing backend is a
//! refusal at run time and never an unconfined start. A host-side tool
//! confined to its own programs (`launch_tool`) has the same rule: where
//! `tool_available` is false it is refused, never run unconfined in its
//! place. The operations with nothing to add above the backend are the
//! backend's own functions, re-exported. Conditions on the target system
//! appear in this module and nowhere else in the sandbox.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::process::ExitStatus;

use systemprompt_traits::OwnedTask;
use tokio::process::Child;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod unsupported;

#[cfg(target_os = "linux")]
pub use linux::{
    CgroupLeaf, cgroup_leaf, enforcement, forbid_inspection, launch_tool, remove_cgroup_leaf,
    tool_available,
};
#[cfg(target_os = "linux")]
pub(super) use linux::{is_confined, launch, probe, verify};
#[cfg(not(target_os = "linux"))]
pub use unsupported::{
    CgroupLeaf, cgroup_leaf, enforcement, forbid_inspection, launch_tool, remove_cgroup_leaf,
    tool_available,
};
#[cfg(not(target_os = "linux"))]
pub(super) use unsupported::{is_confined, launch, probe, verify};

/// A process started inside the sandbox, with the relays that carry its
/// allowed connections out of its network namespace.
///
/// The relays run while
/// this is held and stop when it is dropped; the child is killed then too.
/// Where the program runs in a pid namespace of its own, the child is its
/// supervisor, so a program ended by a signal is reported as an exit with
/// status 128 plus the signal number, not as a signal death.
#[derive(Debug)]
pub struct ConfinedProcess {
    child: Child,
    relays: Vec<OwnedTask<()>>,
}

impl ConfinedProcess {
    #[cfg_attr(
        not(target_os = "linux"),
        expect(dead_code, reason = "no backend constructs one off Linux")
    )]
    const fn new(child: Child, relays: Vec<OwnedTask<()>>) -> Self {
        Self { child, relays }
    }

    pub const fn child(&mut self) -> &mut Child {
        &mut self.child
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.child.wait().await
    }
}

impl Drop for ConfinedProcess {
    fn drop(&mut self) {
        for relay in &self.relays {
            relay.abort();
        }
    }
}
