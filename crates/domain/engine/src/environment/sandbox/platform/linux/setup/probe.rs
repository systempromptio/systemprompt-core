//! Whether this kernel lets an unprivileged process have the pid namespace
//! and the `/proc` the launch gives it. The probe child takes the same
//! namespaces as a launch and goes through the same `PidNamespace::enter`,
//! so a kernel that refuses the `/proc` mount options reports the guarantee
//! absent and every launch falls back, instead of a launch failing. It runs
//! once and is cached before any confined code exists.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::sync::OnceLock;

use super::pidns::{PidNamespace, fork};
use super::{NAMESPACES, check, cstring, write_file};

pub(in super::super) fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| probe().unwrap_or(false))
}

fn probe() -> io::Result<bool> {
    // SAFETY: getuid and getgid cannot fail and touch no memory.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    let maps = [
        (cstring(b"/proc/self/setgroups")?, b"deny".to_vec()),
        (
            cstring(b"/proc/self/uid_map")?,
            format!("{uid} {uid} 1\n").into_bytes(),
        ),
        (
            cstring(b"/proc/self/gid_map")?,
            format!("{gid} {gid} 1\n").into_bytes(),
        ),
    ];
    let namespace = PidNamespace::new(None)?;
    let child = fork()?;
    if child == 0 {
        // SAFETY: unshare touches no memory.
        let entered = check(unsafe { libc::unshare(NAMESPACES | libc::CLONE_NEWPID) }).is_ok()
            && maps
                .iter()
                .all(|(path, line)| write_file(path, line).is_ok())
            && namespace.enter().is_ok();
        // SAFETY: _exit ends the probe's pid 1, or the probe child when it
        // never got that far; the supervisor reports pid 1's status.
        unsafe { libc::_exit(i32::from(!entered)) };
    }
    let mut status = 1;
    // SAFETY: waitpid writes the status into a live integer.
    check(unsafe { libc::waitpid(child, &raw mut status, 0) })?;
    Ok(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0)
}
