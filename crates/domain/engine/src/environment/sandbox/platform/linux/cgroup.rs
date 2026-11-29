//! A cgroup v2 leaf for one confined process tree: its process count, memory
//! and CPU rate are counted across everything it starts, whatever user the
//! processes run as, which per-user resource limits cannot do.
//!
//! The leaf always bounds its process count: a policy that names no count
//! gets `DEFAULT_PIDS_MAX`.
//!
//! The leaf is made under a directory the operator delegated to this server
//! (the parent must list `pids`, `memory` and `cpu` in its
//! `cgroup.subtree_control` and be writable). The child writes itself into
//! the leaf's `cgroup.procs` before anything else, through a descriptor the
//! launcher opened. Dropping the leaf kills whatever is left in it and
//! removes it; a leaf a stopped server left behind is killed and removed the
//! same way by `remove_leftover`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsRawFd as _, OwnedFd, RawFd};
use std::path::{Path, PathBuf};

use crate::environment::policy::ProcessLimits;

const CONTROLLERS: [&str; 3] = ["pids", "memory", "cpu"];
const CPU_PERIOD_MICROS: u64 = 100_000;
const DEFAULT_PIDS_MAX: u32 = 256;

pub(super) fn delegated(parent: &Path) -> bool {
    let Ok(enabled) = std::fs::read_to_string(parent.join("cgroup.subtree_control")) else {
        return false;
    };
    let enabled: Vec<&str> = enabled.split_whitespace().collect();
    let writable = OpenOptions::new()
        .write(true)
        .open(parent.join("cgroup.procs"))
        .is_ok();
    writable && CONTROLLERS.iter().all(|c| enabled.contains(c))
}

/// One process tree's leaf, removed when dropped.
#[derive(Debug)]
pub struct CgroupLeaf {
    dir: PathBuf,
    procs: OwnedFd,
}

fn write(dir: &Path, name: &str, value: &str) -> io::Result<()> {
    use std::io::Write as _;
    OpenOptions::new()
        .write(true)
        .open(dir.join(name))?
        .write_all(value.as_bytes())
}

impl CgroupLeaf {
    pub(super) fn create(parent: &Path, name: &str, limits: ProcessLimits) -> io::Result<Self> {
        if !delegated(parent) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a delegated cgroup", parent.display()),
            ));
        }
        let dir = parent.join(name);
        std::fs::create_dir(&dir)?;
        let made = Self::limit(&dir, limits).and_then(|()| {
            OpenOptions::new()
                .write(true)
                .open(dir.join("cgroup.procs"))
                .map(OwnedFd::from)
        });
        match made {
            Ok(procs) => Ok(Self { dir, procs }),
            Err(error) => {
                if let Err(removal) = std::fs::remove_dir(&dir) {
                    tracing::warn!(error = %removal, dir = %dir.display(), "a half-made cgroup leaf was not removed");
                }
                Err(error)
            },
        }
    }

    fn limit(dir: &Path, limits: ProcessLimits) -> io::Result<()> {
        let processes = limits.processes.unwrap_or(DEFAULT_PIDS_MAX);
        write(dir, "pids.max", &processes.to_string())?;
        if let Some(memory) = limits.memory_bytes {
            write(dir, "memory.max", &memory.to_string())?;
            write(dir, "memory.swap.max", "0").or_else(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(error)
                }
            })?;
        }
        write(
            dir,
            "cpu.max",
            &format!("{CPU_PERIOD_MICROS} {CPU_PERIOD_MICROS}"),
        )
    }

    pub(super) fn procs(&self) -> RawFd {
        self.procs.as_raw_fd()
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.dir
    }
}

fn kill_and_remove(dir: &Path) -> io::Result<()> {
    if let Err(error) = write(dir, "cgroup.kill", "1") {
        tracing::debug!(%error, dir = %dir.display(), "the cgroup leaf was not killed");
    }
    let mut last = Ok(());
    for _ in 0..50 {
        last = std::fs::remove_dir(dir);
        if last.is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    last
}

pub(super) fn remove_leftover(parent: &Path, name: &str) -> io::Result<bool> {
    if name.is_empty() || name.contains(['/', '.']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name:?} is not a cgroup leaf name"),
        ));
    }
    let dir = parent.join(name);
    if !dir.is_dir() {
        return Ok(false);
    }
    kill_and_remove(&dir).map(|()| true)
}

impl Drop for CgroupLeaf {
    fn drop(&mut self) {
        if let Err(error) = kill_and_remove(&self.dir) {
            tracing::warn!(%error, dir = %self.dir.display(), "the cgroup leaf was not removed");
        }
    }
}
