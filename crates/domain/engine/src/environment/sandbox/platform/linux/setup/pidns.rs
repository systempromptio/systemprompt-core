//! A pid namespace of the confined process's own, so no process outside it
//! is visible or addressable by number. The forked child unshares it with
//! the other namespaces and stays outside as the supervisor the launcher
//! holds; its first child is pid 1 inside, mounts a fresh `/proc` that
//! lists only the namespace, and becomes the reaper; pid 1's child runs the
//! program. Termination signals sent to the supervisor are passed down to
//! the program, every orphan is reaped, and the program's exit status comes
//! back up. The fresh `/proc` is a new mount, so it is added to the
//! Landlock ruleset as readable before the restriction applies. When pid 1 ends
//! the kernel ends everything left in the namespace, and pid 1 ends when the
//! supervisor does.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::CString;
use std::io;
use std::sync::OnceLock;

use std::os::fd::RawFd;

use super::{check, cstring, landlock, write_file};

const FORWARDED: [libc::c_int; 7] = [
    libc::SIGCHLD,
    libc::SIGTERM,
    libc::SIGINT,
    libc::SIGHUP,
    libc::SIGQUIT,
    libc::SIGUSR1,
    libc::SIGUSR2,
];

pub(super) const SUPERVISORS: u32 = 2;

pub(super) struct PidNamespace {
    proc_type: CString,
    proc_target: CString,
    root: CString,
    signals: libc::sigset_t,
    ruleset: Option<(RawFd, u64)>,
}

impl PidNamespace {
    pub(super) fn new(ruleset: Option<(RawFd, u64)>) -> io::Result<Self> {
        // SAFETY: an all-zero sigset_t is valid storage; sigemptyset and
        // sigaddset only write into it.
        let signals = unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&raw mut set);
            for signal in FORWARDED {
                libc::sigaddset(&raw mut set, signal);
            }
            set
        };
        Ok(Self {
            proc_type: cstring(b"proc")?,
            proc_target: cstring(b"/proc")?,
            root: cstring(b"/")?,
            signals,
            ruleset,
        })
    }

    pub(super) fn enter(&self) -> io::Result<()> {
        // SAFETY: the mask is built before the fork and alive for the call.
        check(unsafe {
            libc::sigprocmask(
                libc::SIG_BLOCK,
                &raw const self.signals,
                std::ptr::null_mut(),
            )
        })?;
        let first = fork()?;
        if first != 0 {
            self.supervise(first);
        }
        // SAFETY: prctl with integer arguments only.
        check(unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) })?;
        self.mount_proc()
    }

    pub(super) fn start_program(&self) -> io::Result<()> {
        let program = fork()?;
        if program != 0 {
            self.reap(program);
        }
        // SAFETY: the mask is built before the fork and alive for the call.
        check(unsafe {
            libc::sigprocmask(
                libc::SIG_UNBLOCK,
                &raw const self.signals,
                std::ptr::null_mut(),
            )
        })
    }

    fn mount_proc(&self) -> io::Result<()> {
        // SAFETY: NUL-terminated strings that live for the call; null type
        // and data are allowed for a propagation change.
        check(unsafe {
            libc::mount(
                std::ptr::null(),
                self.root.as_ptr(),
                std::ptr::null(),
                libc::MS_REC | libc::MS_PRIVATE,
                std::ptr::null(),
            )
        })?;
        // SAFETY: as above; procfs takes no data.
        check(unsafe {
            libc::mount(
                self.proc_type.as_ptr(),
                self.proc_target.as_ptr(),
                self.proc_type.as_ptr(),
                libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
                std::ptr::null(),
            )
        })?;
        self.ruleset.map_or(Ok(()), |(ruleset, access)| {
            landlock::allow_directory(ruleset, &self.proc_target, access)
        })
    }

    fn supervise(&self, first: libc::pid_t) -> ! {
        close_all();
        loop {
            match self.next_signal() {
                libc::SIGCHLD => {
                    if let Some(status) = reaped(first) {
                        exit_as(status);
                    }
                },
                signal if signal > 0 => {
                    // SAFETY: kill with integer arguments only.
                    unsafe { libc::kill(first, signal) };
                },
                _ => {},
            }
        }
    }

    fn reap(&self, program: libc::pid_t) -> ! {
        close_all();
        loop {
            match self.next_signal() {
                libc::SIGCHLD => loop {
                    let mut status = 0;
                    // SAFETY: waitpid writes the status into a live integer.
                    let pid = unsafe { libc::waitpid(-1, &raw mut status, libc::WNOHANG) };
                    if pid <= 0 {
                        break;
                    }
                    if pid == program {
                        exit_as(status);
                    }
                },
                signal if signal > 0 => {
                    // SAFETY: kill with integer arguments only.
                    unsafe { libc::kill(program, signal) };
                },
                _ => {},
            }
        }
    }

    fn next_signal(&self) -> libc::c_int {
        // SAFETY: the mask is alive for the call; no siginfo is requested.
        unsafe { libc::sigwaitinfo(&raw const self.signals, std::ptr::null_mut()) }
    }
}

fn fork() -> io::Result<libc::pid_t> {
    // SAFETY: the caller is the single-threaded forked child, and both sides
    // only make system calls on memory prepared before the first fork.
    let pid = unsafe { libc::fork() };
    check(pid)?;
    Ok(pid)
}

fn reaped(pid: libc::pid_t) -> Option<libc::c_int> {
    let mut status = 0;
    // SAFETY: waitpid writes the status into a live integer.
    let done = unsafe { libc::waitpid(pid, &raw mut status, libc::WNOHANG) };
    (done == pid).then_some(status)
}

fn exit_as(status: libc::c_int) -> ! {
    let code = if libc::WIFEXITED(status) {
        libc::WEXITSTATUS(status)
    } else {
        128 + libc::WTERMSIG(status)
    };
    // SAFETY: _exit ends this process without running anything else.
    unsafe { libc::_exit(code) }
}

fn close_all() {
    // SAFETY: close_range with integer arguments; nothing here uses a
    // descriptor afterwards.
    let closed = unsafe { libc::syscall(libc::SYS_close_range, 0u32, u32::MAX, 0u32) };
    if closed != 0 {
        for fd in 0..1024 {
            // SAFETY: closing a descriptor number that may not be open.
            unsafe { libc::close(fd) };
        }
    }
}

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
        let flags = libc::CLONE_NEWUSER | libc::CLONE_NEWNS | libc::CLONE_NEWPID;
        // SAFETY: unshare touches no memory.
        let entered = check(unsafe { libc::unshare(flags) }).is_ok()
            && maps
                .iter()
                .all(|(path, line)| write_file(path, line).is_ok());
        if !entered {
            // SAFETY: _exit ends the probe child.
            unsafe { libc::_exit(1) };
        }
        let Ok(inner) = fork() else {
            // SAFETY: as above.
            unsafe { libc::_exit(1) };
        };
        if inner == 0 {
            let code = i32::from(namespace.mount_proc().is_err());
            // SAFETY: as above.
            unsafe { libc::_exit(code) };
        }
        let mut status = 1;
        // SAFETY: waitpid writes the status into a live integer.
        unsafe { libc::waitpid(inner, &raw mut status, 0) };
        exit_as(status);
    }
    let mut status = 1;
    // SAFETY: waitpid writes the status into a live integer.
    check(unsafe { libc::waitpid(child, &raw mut status, 0) })?;
    Ok(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0)
}
