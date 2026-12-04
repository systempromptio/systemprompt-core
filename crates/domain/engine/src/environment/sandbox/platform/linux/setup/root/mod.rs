//! The confined process's own root. Where the policy names what may be read,
//! the child builds a root of its own in its mount namespace before anything
//! else is mounted there: a small tmpfs holding only the system directories,
//! the policy's roots, the program file, the devices it may use, `/proc` and
//! the name file, each bound at its own path (a system path that is a symlink
//! on the node is recreated as the same symlink). It then pivots into that
//! root and, once pid 1 has mounted its fresh `/proc`, detaches the node's
//! whole mount tree and remounts the new root read only, so
//! `/proc/self/mountinfo` lists those mounts and nothing else of the
//! node. Landlock still decides every access: its rules hold the node's
//! inodes, which the bound paths are.
//!
//! A source inside one already bound (or behind a symlink already recreated)
//! is reached through it and is not bound again, so no directory is ever made
//! on the node's own filesystem. A policy that reads everything keeps the
//! node's root, since every path is then meant to be visible.
//!
//! A root of its own needs a pid namespace that mounts a fresh `/proc` in it:
//! binding the node's `/proc` would show the node's mounts and its other
//! processes, so where no pid namespace can be had the launch is refused.
//!
//! The staging directory the tmpfs is mounted on is made empty in the
//! launcher and held by a `Staging` guard, which removes it once the child
//! is started or on any early return; the mounts exist only in the child's
//! namespace.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::CString;
use std::io;
use std::path::{Path, PathBuf};

use systemprompt_models::sessions::{AbsolutePath, ModeUnavailable};

use super::super::SYSTEM_READ;
use super::{check, cstring};
use crate::environment::contract::ProcessSpec;
use crate::environment::error::EnvironmentError;
use crate::environment::policy::{ReadScope, SandboxPolicy};

mod plan;
use plan::{Planner, Step, path_c};

const STAGING_PREFIX: &str = "systemprompt-sandbox-root-";
const OLD_ROOT: &str = ".old-root";
const ROOT_OPTIONS: &[u8] = b"mode=0755,size=1m,nr_inodes=4096";

pub(in super::super) struct Staging(Option<PathBuf>);

impl Staging {
    pub(in super::super) const fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Some(staging) = self.0.take() {
            Root::remove_staging(&staging);
        }
    }
}

pub(in super::super) struct Root {
    staging: PathBuf,
    staging_c: CString,
    tmpfs: CString,
    options: CString,
    steps: Vec<Step>,
    old: CString,
    old_inside: CString,
    slash: CString,
    cwd: CString,
}

impl Root {
    // Why: `None` when the policy reads everything, which keeps the node's
    // root; refused when a root of its own would need the node's `/proc`.
    pub(in super::super) fn plan(
        policy: &SandboxPolicy,
        spec: &ProcessSpec,
        hosts: Option<&Path>,
        own_proc: bool,
    ) -> Result<Option<Self>, EnvironmentError> {
        let ReadScope::Roots(readable) = &policy.readable_roots else {
            return Ok(None);
        };
        let mut sources: Vec<&Path> = SYSTEM_READ.iter().map(Path::new).collect();
        sources.extend(readable.iter().map(AbsolutePath::as_path));
        sources.extend(policy.writable_roots.iter().map(AbsolutePath::as_path));
        let program = Path::new(&spec.program);
        if program.is_absolute() {
            sources.push(program);
        }
        if sources.iter().any(|source| source.parent().is_none()) {
            return Ok(None);
        }
        if !own_proc {
            return Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend,
            ));
        }
        sources.sort();
        sources.dedup();
        sources.sort_by_key(|source| source.components().count());
        let staging =
            std::env::temp_dir().join(format!("{STAGING_PREFIX}{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir(&staging)?;
        let guard = Staging::new(staging.clone());
        let mut planner = Planner::new(staging);
        planner.lay_out(&sources, hosts)?;
        let staging = planner.staging;
        let root = Self {
            staging_c: path_c(&staging)?,
            old: path_c(&staging.join(OLD_ROOT))?,
            staging,
            tmpfs: cstring(b"tmpfs")?,
            options: cstring(ROOT_OPTIONS)?,
            steps: planner.steps,
            old_inside: path_c(&Path::new("/").join(OLD_ROOT))?,
            slash: cstring(b"/")?,
            cwd: path_c(&spec.cwd)?,
        };
        // Why: from here the launcher's own guard owns the removal.
        guard.keep();
        Ok(Some(root))
    }

    pub(in super::super) fn staging(&self) -> &Path {
        &self.staging
    }

    fn remove_staging(staging: &Path) {
        if let Err(error) = std::fs::remove_dir(staging) {
            tracing::debug!(error = %error, "the sandbox root's staging directory was not removed");
        }
    }

    pub(super) fn enter(&self) -> io::Result<()> {
        mount(
            None,
            &self.slash,
            None,
            libc::MS_REC | libc::MS_PRIVATE,
            None,
        )?;
        mount(
            Some(&self.tmpfs),
            &self.staging_c,
            Some(&self.tmpfs),
            libc::MS_NOSUID | libc::MS_NODEV,
            Some(&self.options),
        )?;
        for step in &self.steps {
            match step {
                Step::Dir(at) => make_dir(at)?,
                Step::File(at) => make_file(at)?,
                Step::Link { target, at } => {
                    // SAFETY: two NUL-terminated strings built before the fork.
                    check(unsafe { libc::symlink(target.as_ptr(), at.as_ptr()) })?;
                },
                Step::Bind { source, at, flags } => {
                    mount(Some(source), at, None, *flags, None)?;
                },
            }
        }
        make_dir(&self.old)?;
        // SAFETY: pivot_root with two NUL-terminated paths built before the fork.
        let pivoted = unsafe {
            libc::syscall(
                libc::SYS_pivot_root,
                self.staging_c.as_ptr(),
                self.old.as_ptr(),
            )
        };
        if pivoted != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: chdir on a NUL-terminated path built before the fork.
        check(unsafe { libc::chdir(self.slash.as_ptr()) })
    }

    // Why: the kernel refuses a fresh `/proc` in a user namespace whose mount
    // tree shows no proc mount already, so the node's tree stays attached
    // until pid 1 has mounted its own.
    pub(super) fn detach_node(&self) -> io::Result<()> {
        // SAFETY: umount2 on a NUL-terminated path built before the fork.
        check(unsafe { libc::umount2(self.old_inside.as_ptr(), libc::MNT_DETACH) })?;
        // SAFETY: rmdir on a NUL-terminated path built before the fork.
        check(unsafe { libc::rmdir(self.old_inside.as_ptr()) })?;
        mount(
            None,
            &self.slash,
            None,
            libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV,
            None,
        )?;
        // SAFETY: as above.
        check(unsafe { libc::chdir(self.cwd.as_ptr()) })
    }
}

fn mount(
    source: Option<&CString>,
    target: &CString,
    kind: Option<&CString>,
    flags: libc::c_ulong,
    data: Option<&CString>,
) -> io::Result<()> {
    let pointer = |text: Option<&CString>| text.map_or(std::ptr::null(), |text| text.as_ptr());
    // SAFETY: NUL-terminated strings built before the fork, or null where the
    // call allows it (a propagation change, a bind, a remount).
    check(unsafe {
        libc::mount(
            pointer(source),
            target.as_ptr(),
            pointer(kind),
            flags,
            pointer(data).cast(),
        )
    })
}

pub(super) fn bind_hosts(slash: &CString, source: &CString, target: &CString) -> io::Result<()> {
    mount(None, slash, None, libc::MS_REC | libc::MS_PRIVATE, None)?;
    mount(Some(source), target, None, libc::MS_BIND, None)
}

fn exists_already(result: libc::c_int) -> io::Result<()> {
    match check(result) {
        Err(error) if error.raw_os_error() == Some(libc::EEXIST) => Ok(()),
        other => other,
    }
}

fn make_dir(at: &CString) -> io::Result<()> {
    // SAFETY: mkdir on a NUL-terminated path built before the fork.
    exists_already(unsafe { libc::mkdir(at.as_ptr(), 0o755) })
}

fn make_file(at: &CString) -> io::Result<()> {
    // SAFETY: open and close on a NUL-terminated path built before the fork.
    let fd = unsafe {
        libc::open(
            at.as_ptr(),
            libc::O_CREAT | libc::O_WRONLY | libc::O_CLOEXEC,
            0o644,
        )
    };
    check(fd)?;
    // SAFETY: closing the descriptor opened above.
    unsafe { libc::close(fd) };
    Ok(())
}
