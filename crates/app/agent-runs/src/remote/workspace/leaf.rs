//! [`CheckoutLeaf`]: the cgroup leaf a repository checkout runs in, under the
//! node's delegated parent. The shell that starts git moves itself into the
//! leaf first, so every process git starts is born there; the leaf is killed
//! and emptied when the clone ends, so a helper that calls `setsid` and
//! leaves the process group still dies with it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::process::Command;
use tokio::time::Instant;

use super::{GIT, hardened};

const SH: &str = "/bin/sh";
const GROUP_GONE: Duration = Duration::from_secs(5);
const LEAF_GONE_POLL: Duration = Duration::from_millis(20);
// Why: `echo 0` into `cgroup.procs` moves the writing shell itself, so git and
// everything it starts are created inside the leaf, with no window in which
// a child could start outside it.
const JOIN_LEAF_THEN_EXEC: &str = r#"echo 0 > "$0" && exec "$@""#;

/// A cgroup leaf of its own for one checkout, under the node's delegated
/// parent. Dropping it kills what is left in it and removes it.
#[derive(Debug)]
pub struct CheckoutLeaf {
    dir: PathBuf,
}

impl CheckoutLeaf {
    pub fn create(parent: &Path, name: &str) -> std::io::Result<Self> {
        if name.is_empty() || name.contains(['/', '.']) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{name:?} is not a cgroup leaf name"),
            ));
        }
        let dir = parent.join(name);
        if dir.is_dir() {
            kill_leaf(&dir);
            remove_leaf(&dir)?;
        }
        std::fs::create_dir(&dir)?;
        Ok(Self { dir })
    }

    #[must_use]
    pub fn procs(&self) -> PathBuf {
        self.dir.join("cgroup.procs")
    }

    #[must_use]
    pub fn run_in(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(SH);
        command
            .args(["-c", JOIN_LEAF_THEN_EXEC])
            .arg(self.procs())
            .arg(program);
        command
    }

    #[must_use]
    pub fn git(&self, dir: &Path) -> Command {
        hardened(self.run_in(GIT), dir)
    }

    pub async fn kill_all(&self) {
        let deadline = Instant::now() + GROUP_GONE;
        loop {
            kill_leaf(&self.dir);
            if leaf_pids(&self.dir).is_empty() {
                return;
            }
            if Instant::now() >= deadline {
                tracing::warn!(dir = %self.dir.display(), "a killed checkout leaf outlived its wait");
                return;
            }
            tokio::time::sleep(LEAF_GONE_POLL).await;
        }
    }
}

impl Drop for CheckoutLeaf {
    fn drop(&mut self) {
        kill_leaf(&self.dir);
        if let Err(error) = remove_leaf(&self.dir) {
            tracing::warn!(%error, dir = %self.dir.display(), "the checkout cgroup leaf was not removed");
        }
    }
}

fn leaf_pids(dir: &Path) -> Vec<i32> {
    std::fs::read_to_string(dir.join("cgroup.procs"))
        .map(|procs| {
            procs
                .lines()
                .filter_map(|pid| pid.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

// Why: `cgroup.kill` (Linux 5.14) kills the whole leaf at once; on an older
// kernel every process listed in it is killed one by one, and the caller
// polls until the list is empty.
fn kill_leaf(dir: &Path) {
    let killed = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join("cgroup.kill"))
        .and_then(|mut kill| kill.write_all(b"1"));
    if killed.is_ok() {
        return;
    }
    #[cfg(unix)]
    for pid in leaf_pids(dir) {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;
        if let Err(error) = kill(Pid::from_raw(pid), Signal::SIGKILL) {
            tracing::debug!(pid, %error, "a checkout process was not killed");
        }
    }
}

fn remove_leaf(dir: &Path) -> std::io::Result<()> {
    let mut last = Ok(());
    for _ in 0..50 {
        last = std::fs::remove_dir(dir);
        if last.is_ok() {
            return Ok(());
        }
        std::thread::sleep(LEAF_GONE_POLL);
    }
    last
}
