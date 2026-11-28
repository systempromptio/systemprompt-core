//! Landlock, the kernel's unprivileged file-access restriction, through its
//! three system calls. A ruleset is built in the launching process; the
//! child restricts itself to it just before it runs its program, and from
//! then on neither it nor anything it starts can lift the restriction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![expect(
    unsafe_code,
    reason = "Landlock is reached through raw system calls with C structures; there is no safe \
              binding in the dependency set"
)]

use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

const CREATE_RULESET_VERSION: libc::c_uint = 1;
const RULE_PATH_BENEATH: libc::c_int = 1;

pub(super) const EXECUTE: u64 = 1 << 0;
pub(super) const WRITE_FILE: u64 = 1 << 1;
pub(super) const READ_FILE: u64 = 1 << 2;
pub(super) const READ_DIR: u64 = 1 << 3;
const REFER: u64 = 1 << 13;
const TRUNCATE: u64 = 1 << 14;
pub(super) const IOCTL_DEV: u64 = 1 << 15;

/// What reading a tree takes: listing it, reading its files, running them.
pub(super) const READ: u64 = EXECUTE | READ_FILE | READ_DIR;

/// The rights that apply to a file rather than a directory.
const FILE_RIGHTS: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

/// The Landlock ABI version this kernel offers, or `None` when it has none
/// (built without it, or not enabled at boot).
pub(super) fn abi() -> Option<u32> {
    // SAFETY: with a null attribute, size zero and the version flag the call
    // only reports the ABI version; no memory is read or written.
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0_usize,
            CREATE_RULESET_VERSION,
        )
    };
    u32::try_from(version).ok().filter(|v| *v >= 1)
}

/// Every file-system right an ABI version knows: all of them are handled, so
/// whatever a rule does not grant is denied.
const fn handled(abi: u32) -> u64 {
    let mut rights = (1 << 13) - 1;
    if abi >= 2 {
        rights |= REFER;
    }
    if abi >= 3 {
        rights |= TRUNCATE;
    }
    if abi >= 5 {
        rights |= IOCTL_DEV;
    }
    rights
}

/// A ruleset under construction, and then the one the child enforces.
#[derive(Debug)]
pub(super) struct Ruleset {
    fd: OwnedFd,
    handled: u64,
}

impl Ruleset {
    pub(super) fn new(abi: u32) -> io::Result<Self> {
        let handled = handled(abi);
        let attr = RulesetAttr {
            handled_access_fs: handled,
        };
        // SAFETY: `attr` is a live, initialised structure of the size passed.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &raw const attr,
                size_of::<RulesetAttr>(),
                0_u32,
            )
        };
        let fd = RawFd::try_from(fd).map_err(|_| io::Error::last_os_error())?;
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call returned a new descriptor that nothing else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Self { fd, handled })
    }

    // Every right the ruleset handles, for a tree granted in full.
    pub(super) const fn all(&self) -> u64 {
        self.handled
    }

    /// Allow `access` beneath `path`. A path that does not exist grants
    /// nothing and is not an error; on a file, only the file rights apply.
    pub(super) fn allow(&self, path: &Path, access: u64) -> io::Result<()> {
        let name = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        // SAFETY: `name` is a NUL-terminated path; O_PATH opens no content.
        let raw = unsafe { libc::open(name.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if raw < 0 {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(error)
            };
        }
        // SAFETY: `open` returned a new descriptor that nothing else owns.
        let parent = unsafe { OwnedFd::from_raw_fd(raw) };
        let mask = if std::fs::metadata(path)?.is_dir() {
            self.handled
        } else {
            FILE_RIGHTS & self.handled
        };
        let attr = PathBeneathAttr {
            allowed_access: access & mask,
            parent_fd: parent.as_raw_fd(),
        };
        // SAFETY: `attr` is a live, initialised structure and both
        // descriptors are open for the duration of the call.
        let added = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                self.fd.as_raw_fd(),
                RULE_PATH_BENEATH,
                &raw const attr,
                0_u32,
            )
        };
        if added != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn raw(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

/// Restrict the calling thread, and everything it starts, to `ruleset`.
/// Called in the forked child, where it is the only thread; allocates
/// nothing.
pub(super) fn restrict_self(ruleset: RawFd) -> io::Result<()> {
    // SAFETY: plain system call on an open descriptor; no memory involved.
    let restricted = unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0_u32) };
    if restricted == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
