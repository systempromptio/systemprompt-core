//! Landlock, the kernel's unprivileged file-access restriction, through its
//! three system calls. A ruleset is built in the launching process; the
//! child restricts itself to it just before it runs its program, and from
//! then on neither it nor anything it starts can lift the restriction. From
//! ABI 6 the ruleset also scopes signals and abstract unix sockets to the
//! domain, so nothing confined can signal or reach a process outside it.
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
const SCOPE_ABI: u32 = 6;
const SCOPE_ABSTRACT_UNIX_SOCKET: u64 = 1 << 0;
const SCOPE_SIGNAL: u64 = 1 << 1;
const RULE_PATH_BENEATH: libc::c_int = 1;

pub(super) const EXECUTE: u64 = 1 << 0;
pub(super) const WRITE_FILE: u64 = 1 << 1;
pub(super) const READ_FILE: u64 = 1 << 2;
pub(super) const READ_DIR: u64 = 1 << 3;
pub(super) const REMOVE_DIR: u64 = 1 << 4;
const REFER: u64 = 1 << 13;
const TRUNCATE: u64 = 1 << 14;
pub(super) const IOCTL_DEV: u64 = 1 << 15;

pub(super) const READ: u64 = EXECUTE | READ_FILE | READ_DIR;

const FILE_RIGHTS: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

pub(super) fn abi() -> Option<u32> {
    // SAFETY: with a null attribute, size zero and the version flag the call
    // only reports the ABI version; no memory is read or written.
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0usize,
            CREATE_RULESET_VERSION,
        )
    };
    u32::try_from(version).ok().filter(|v| *v >= 1)
}

pub(super) const fn scopes_signals(abi: u32) -> bool {
    abi >= SCOPE_ABI
}

const fn scoped(abi: u32) -> u64 {
    if scopes_signals(abi) {
        SCOPE_ABSTRACT_UNIX_SOCKET | SCOPE_SIGNAL
    } else {
        0
    }
}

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
            handled_access_net: 0,
            scoped: scoped(abi),
        };
        // SAFETY: `attr` is a live, initialised structure of the size passed.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &raw const attr,
                size_of::<RulesetAttr>(),
                0u32,
            )
        };
        let fd = RawFd::try_from(fd).map_err(io::Error::other)?;
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call returned a new descriptor that nothing else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Self { fd, handled })
    }

    pub(super) const fn all(&self) -> u64 {
        self.handled
    }

    pub(super) fn allow(&self, path: &Path, access: u64) -> io::Result<()> {
        self.add(path, access, false)
    }

    // Why: Grants `access` beneath `path` only when no component of it is a
    // symlink, so the root the rule holds is the one that was checked; a
    // symlink anywhere on the way fails with `ELOOP`.
    pub(super) fn allow_exact(&self, path: &Path, access: u64) -> io::Result<()> {
        self.add(path, access, true)
    }

    fn add(&self, path: &Path, access: u64, exact: bool) -> io::Result<()> {
        let name = CString::new(path.as_os_str().as_bytes())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let raw = if exact {
            open_exact(&name)
        } else {
            // SAFETY: `name` is a NUL-terminated path; O_PATH opens no content.
            unsafe { libc::open(name.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) }
        };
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
                0u32,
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

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

fn open_exact(name: &CString) -> RawFd {
    let how = OpenHow {
        flags: u64::from(libc::O_PATH.unsigned_abs() | libc::O_CLOEXEC.unsigned_abs()),
        mode: 0,
        resolve: libc::RESOLVE_NO_SYMLINKS,
    };
    // SAFETY: `name` is NUL-terminated and `how` a live, initialised structure
    // of the size passed; O_PATH opens no content.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            libc::AT_FDCWD,
            name.as_ptr(),
            &raw const how,
            size_of::<OpenHow>(),
        )
    };
    RawFd::try_from(fd).unwrap_or(-1)
}

pub(super) fn allow_directory(ruleset: RawFd, path: &CString, access: u64) -> io::Result<()> {
    // SAFETY: `path` is NUL-terminated and built before the fork; O_PATH
    // opens no content and the descriptor is closed below.
    let parent = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    if parent < 0 {
        return Err(io::Error::last_os_error());
    }
    let attr = PathBeneathAttr {
        allowed_access: access,
        parent_fd: parent,
    };
    // SAFETY: `attr` is a live, initialised structure and both descriptors
    // are open for the duration of the call; nothing is allocated.
    let added = unsafe {
        libc::syscall(
            libc::SYS_landlock_add_rule,
            ruleset,
            RULE_PATH_BENEATH,
            &raw const attr,
            0u32,
        )
    };
    let error = io::Error::last_os_error();
    // SAFETY: closing the descriptor opened above.
    unsafe { libc::close(parent) };
    if added == 0 { Ok(()) } else { Err(error) }
}

pub(super) fn restrict_self(ruleset: RawFd) -> io::Result<()> {
    // SAFETY: plain system call on an open descriptor; no memory involved.
    let restricted = unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0u32) };
    if restricted == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
