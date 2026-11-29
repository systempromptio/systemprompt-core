//! What the kernel reports about this process's confinement: the status
//! fields the launch sets, the interfaces of its network namespace, and a
//! write Landlock must refuse.
//!
//! What this proves, precisely: the process cannot gain privileges, runs
//! under a system-call filter, has no network but loopback, and is refused,
//! with Landlock's `EACCES` (not a read-only mount's `EROFS`), the creation
//! of a file in a directory its launcher made outside the stated writable
//! roots. It does not prove the
//! writable roots in force are exactly the stated ones: another confinement
//! built to pass these checks would pass them. The statement is trusted
//! because only the launcher, outside the sandbox, starts the runtime and
//! hands it the probe; the checks defeat a process that merely claims to be
//! confined, not a launcher that lies.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::OpenOptions;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::environment::host;
use crate::environment::sandbox::verified::{PROBE, Unverified};

const OWNER_WRITE: u32 = 0o200;

pub(in crate::environment::sandbox) fn verify(writable: &[PathBuf]) -> Result<(), Unverified> {
    let status = std::fs::read_to_string("/proc/self/status")
        .map_err(|_unreadable| Unverified::NoNewPrivileges)?;
    if field(&status, "NoNewPrivs:") != Some("1") {
        return Err(Unverified::NoNewPrivileges);
    }
    if field(&status, "Seccomp:") != Some("2") {
        return Err(Unverified::NoSystemCallFilter);
    }
    only_loopback()?;
    let uid = field(&status, "Uid:")
        .and_then(|ids| ids.split_whitespace().next())
        .and_then(|real| real.parse::<u32>().ok());
    files(writable, uid)
}

fn field<'a>(status: &'a str, name: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .map(str::trim)
}

fn only_loopback() -> Result<(), Unverified> {
    let devices = std::fs::read_to_string("/proc/self/net/dev")
        .map_err(|_unreadable| Unverified::NetworkNotIsolated)?;
    let mut names = devices
        .lines()
        .skip(2)
        .filter_map(|line| line.split_once(':'))
        .map(|(name, _)| name.trim());
    if names.all(|name| name == "lo") {
        Ok(())
    } else {
        Err(Unverified::NetworkNotIsolated)
    }
}

// Why: The probe directory is this user's and writable by its mode, so only
// a confinement refuses a file created in it; a write that succeeds means
// nothing enforces the policy's roots.
fn files(writable: &[PathBuf], uid: Option<u32>) -> Result<(), Unverified> {
    let probe = std::env::var_os(PROBE)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or(Unverified::NoProbe)?;
    let probe = host::settle(&probe);
    if writable
        .iter()
        .any(|root| probe.starts_with(root) || root.starts_with(&probe))
    {
        return Err(Unverified::ProbeWritableByPolicy);
    }
    let meta = std::fs::metadata(&probe).map_err(|_missing| Unverified::NoProbe)?;
    if !meta.is_dir() || Some(meta.uid()) != uid || meta.mode() & OWNER_WRITE == 0 {
        return Err(Unverified::NoProbe);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let target = probe.join(format!(".probe-{}-{nanos}", std::process::id()));
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
    {
        Ok(file) => {
            drop(file);
            if let Err(error) = std::fs::remove_file(&target) {
                tracing::warn!(%error, "the sandbox probe file could not be removed");
            }
            Err(Unverified::FilesNotEnforced)
        },
        Err(error) if error.raw_os_error() == Some(libc::EACCES) => Ok(()),
        Err(_other) => Err(Unverified::FilesNotEnforced),
    }
}
