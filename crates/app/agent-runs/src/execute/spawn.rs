//! Spawns the host as an owned child leading its own process group.
//!
//! [`OwnedChild`] pairs the tokio child with a [`KillGuard`] that sends
//! `SIGKILL` to the whole group when dropped, so a cancelled, timed-out or
//! panicking run never leaves a grandchild (a tool the host started) behind.
//! The repository checkout of a `Remote` session holds one over its clone the
//! same way, and waits until the group is gone before the tree is removed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use tokio::process::Child;

use super::command::build_command;
use crate::error::{AgentRunsError, AgentRunsResult};
use crate::host::HostInvocation;

const TERM_GRACE: Duration = Duration::from_secs(5);

const GONE_POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub(crate) struct KillGuard {
    pgid: Option<u32>,
}

impl KillGuard {
    pub(crate) fn of(child: &Child) -> Self {
        Self { pgid: child.id() }
    }

    pub(crate) fn kill_group(&self) {
        signal_group(self.pgid, GroupSignal::Kill);
    }

    pub(crate) async fn wait_gone(&self, within: Duration) {
        let deadline = tokio::time::Instant::now() + within;
        while group_alive(self.pgid) {
            if tokio::time::Instant::now() >= deadline {
                tracing::warn!(pgid = ?self.pgid, "a killed process group outlived its wait");
                return;
            }
            tokio::time::sleep(GONE_POLL).await;
        }
    }
}

impl Drop for KillGuard {
    fn drop(&mut self) {
        self.kill_group();
    }
}

#[derive(Debug)]
pub(super) struct OwnedChild {
    pub child: Child,
    pub guard: KillGuard,
}

pub(super) fn spawn_owned_supervised(invocation: &HostInvocation) -> AgentRunsResult<OwnedChild> {
    let child = build_command(invocation)
        .spawn()
        .map_err(|source| AgentRunsError::Spawn {
            program: invocation.program.clone(),
            source,
        })?;
    let guard = KillGuard::of(&child);
    Ok(OwnedChild { child, guard })
}

impl OwnedChild {
    pub(super) async fn terminate_group_gracefully(&mut self) -> Option<i32> {
        signal_group(self.guard.pgid, GroupSignal::Term);
        let waited = tokio::time::timeout(TERM_GRACE, self.child.wait()).await;
        self.guard.kill_group();
        match waited {
            Ok(Ok(status)) => status.code(),
            Ok(Err(error)) => {
                tracing::warn!(%error, "headless child wait failed after SIGTERM");
                None
            },
            Err(_elapsed) => {
                if let Err(error) = self.child.kill().await {
                    tracing::warn!(%error, "headless child kill failed");
                }
                None
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum GroupSignal {
    Term,
    Kill,
}

#[cfg(unix)]
fn signal_group(pgid: Option<u32>, signal: GroupSignal) {
    use nix::errno::Errno;
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;

    let Some(raw) = pgid.and_then(|pid| i32::try_from(pid).ok()) else {
        return;
    };
    let signal = match signal {
        GroupSignal::Term => Signal::SIGTERM,
        GroupSignal::Kill => Signal::SIGKILL,
    };
    match killpg(Pid::from_raw(raw), signal) {
        Ok(()) | Err(Errno::ESRCH) => {},
        Err(error) => tracing::warn!(pgid = raw, %error, "headless process group signal failed"),
    }
}

#[cfg(not(unix))]
const fn signal_group(_pgid: Option<u32>, _signal: GroupSignal) {}

// Why: a group whose leader was reaped still answers signal 0 while any member
// lives, so the probe reports the whole tree, not only the leader.
#[cfg(unix)]
fn group_alive(pgid: Option<u32>) -> bool {
    use nix::errno::Errno;
    use nix::sys::signal::killpg;
    use nix::unistd::Pid;

    let Some(raw) = pgid.and_then(|pid| i32::try_from(pid).ok()) else {
        return false;
    };
    !matches!(killpg(Pid::from_raw(raw), None), Err(Errno::ESRCH))
}

#[cfg(not(unix))]
const fn group_alive(_pgid: Option<u32>) -> bool {
    false
}
