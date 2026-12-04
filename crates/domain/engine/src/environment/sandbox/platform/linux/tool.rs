//! A host-side tool confined to the programs it is made of. The child sets
//! `no_new_privs`, installs the system-call filter with every socket refused
//! (so no network and no unix-domain socket), and restricts itself to a
//! Landlock ruleset in which only the named executables carry the execute
//! right: the system's library and data directories and the named roots are
//! readable, the named writable roots are writable, and nothing anywhere may
//! be executed but the named files and directories. Whatever the program
//! later reads from a file that another party controls, it cannot start a
//! program that party chose. No namespace is made, so this needs neither user
//! namespaces nor a helper, only Landlock and seccomp.
//!
//! The process that is about to hold a secret calls [`forbid_inspection`]:
//! a non-dumpable process cannot be opened through `/proc/<pid>/mem` or
//! `environ`, nor attached, by another process of the same user without
//! `CAP_SYS_PTRACE`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![expect(
    unsafe_code,
    reason = "no_new_privs, the system-call filter and the dumpable flag are set through prctl"
)]

use std::io;
use std::os::fd::RawFd;
use std::path::Path;

use systemprompt_models::sessions::ModeUnavailable;
use tokio::process::Child;

use super::landlock::{self, Ruleset};
use super::{pre_exec, seccomp};
use crate::environment::contract::ProcessSpec;
use crate::environment::error::EnvironmentError;
use crate::environment::host;
use crate::environment::sandbox::ToolConfinement;

const SYSTEM_READ: [&str; 8] = [
    "/usr/lib",
    "/usr/lib32",
    "/usr/lib64",
    "/lib",
    "/lib32",
    "/lib64",
    "/usr/share",
    "/etc",
];

const DEVICES: [&str; 3] = ["/dev/null", "/dev/zero", "/dev/urandom"];

#[must_use]
pub fn available() -> bool {
    landlock::abi().is_some() && seccomp::supported()
}

fn ruleset(confinement: &ToolConfinement) -> io::Result<Ruleset> {
    let abi = landlock::abi().ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))?;
    let rules = Ruleset::new(abi)?;
    let read = landlock::READ_FILE | landlock::READ_DIR;
    for system in SYSTEM_READ {
        rules.allow(Path::new(system), read)?;
    }
    for root in &confinement.readable {
        rules.allow_exact(root, read)?;
    }
    for program in &confinement.executable {
        rules.allow_exact(program, read | landlock::EXECUTE)?;
    }
    let write = rules.all() & !landlock::EXECUTE;
    for root in &confinement.writable {
        rules.allow_exact(root, write)?;
    }
    for parent in &confinement.removable {
        rules.allow_exact(parent, read | landlock::REMOVE_DIR)?;
    }
    for device in DEVICES {
        rules.allow(
            Path::new(device),
            landlock::READ_FILE | landlock::WRITE_FILE,
        )?;
    }
    Ok(rules)
}

pub fn launch(
    confinement: &ToolConfinement,
    spec: &ProcessSpec,
) -> Result<Child, EnvironmentError> {
    if !available() {
        return Err(EnvironmentError::Unavailable(
            ModeUnavailable::NoSandboxBackend,
        ));
    }
    let rules = ruleset(confinement)?;
    let mut filter = seccomp::program(seccomp::Sockets::None)?
        .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))?;
    let ruleset = rules.raw();
    let mut command = host::command(spec);
    command.env_clear();
    command.envs(spec.env.iter().map(|(name, value)| (name, value)));
    pre_exec(&mut command, move || confine(ruleset, &mut filter));
    let spawned = command.spawn();
    drop(rules);
    Ok(spawned?)
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

// Why: Runs between fork and exec: only system calls on memory prepared
// before the fork.
fn confine(ruleset: RawFd, filter: &mut [libc::sock_filter]) -> io::Result<()> {
    // SAFETY: prctl with integer arguments only.
    check(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) })?;
    let program = libc::sock_fprog {
        len: u16::try_from(filter.len()).map_err(io::Error::other)?,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: `program` points at the filter built before the fork, alive for
    // the call; no_new_privs is already set.
    check(unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER,
            &raw const program,
            0,
            0,
        )
    })?;
    landlock::restrict_self(ruleset)
}

pub fn forbid_inspection() -> io::Result<()> {
    // SAFETY: prctl with integer arguments only.
    check(unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) })
}
