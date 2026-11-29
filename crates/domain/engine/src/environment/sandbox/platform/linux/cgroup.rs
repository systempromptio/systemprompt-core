//! A cgroup v2 leaf for one confined process tree: its process count, memory
//! and CPU rate are counted across everything it starts, whatever user the
//! processes run as, which per-user resource limits cannot do.
//!
//! The leaf is made under a directory the operator delegated to this server
//! (the parent must list `pids`, `memory` and `cpu` in its
//! `cgroup.subtree_control` and be writable). The child writes itself into
//! the leaf's `cgroup.procs` before anything else, through a descriptor the
//! launcher opened. Dropping the leaf kills whatever is left in it and
//! removes it.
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

/// Whether `parent` is a cgroup v2 directory delegated to this process with
/// every controller a leaf needs.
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
    std::fs::write(dir.join(name), value)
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
        if let Some(processes) = limits.processes {
            write(dir, "pids.max", &processes.to_string())?;
        }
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

impl Drop for CgroupLeaf {
    fn drop(&mut self) {
        if let Err(error) = write(&self.dir, "cgroup.kill", "1") {
            tracing::debug!(%error, dir = %self.dir.display(), "the cgroup leaf was not killed");
        }
        for _ in 0..50 {
            if std::fs::remove_dir(&self.dir).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        tracing::warn!(dir = %self.dir.display(), "the cgroup leaf was not removed");
    }
}
