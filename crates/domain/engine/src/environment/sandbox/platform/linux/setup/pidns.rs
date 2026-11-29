//! A pid namespace of the confined process's own, so no process outside it
//! is visible or addressable by number. The forked child unshares it with
//! the other namespaces and stays outside as the supervisor the launcher
//! holds; its first child is pid 1 inside, mounts a fresh `/proc` that
//! lists only the namespace's processes and none of the kernel's own files
//! (`subset=pid`), and becomes the reaper; pid 1's child runs the program.
//! Termination signals sent to the supervisor are passed down to the
//! program, every orphan is reaped, and the program's exit status comes back
//! up. The fresh `/proc` is a new mount, so it is added to the Landlock
//! ruleset as readable before the restriction applies. When pid 1 ends the
//! kernel ends everything left in the namespace, and pid 1 ends when the
//! supervisor does: by the parent-death signal once it is set, and before
//! that by finding the supervisor's end of a pipe already closed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::CString;
use std::io;
use std::os::fd::RawFd;

use super::{check, cstring, landlock};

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
    proc_data: CString,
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
            proc_data: cstring(b"subset=pid,hidepid=invisible")?,
            root: cstring(b"/")?,
            signals,
            ruleset,
        })
    }

    pub(super) fn enter(&self) -> io::Result<()> {
        // Why: a launcher that ignores SIGCHLD would have its children reaped
        // by the kernel and the supervisor would wait for them forever.
        // SAFETY: signal with integer arguments only.
        if unsafe { libc::signal(libc::SIGCHLD, libc::SIG_DFL) } == libc::SIG_ERR {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the mask is built before the fork and alive for the call.
        check(unsafe {
            libc::sigprocmask(
                libc::SIG_BLOCK,
                &raw const self.signals,
                std::ptr::null_mut(),
            )
        })?;
        let mut alive: [RawFd; 2] = [-1; 2];
        // SAFETY: `alive` has room for the two descriptors the call writes.
        check(unsafe { libc::pipe2(alive.as_mut_ptr(), libc::O_CLOEXEC) })?;
        let [watch, held] = alive;
        let first = fork()?;
        if first != 0 {
            self.supervise(first, held);
        }
        // SAFETY: closing pid 1's copy of the supervisor's end.
        unsafe { libc::close(held) };
        // SAFETY: prctl with integer arguments only.
        check(unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) })?;
        let mut poll = libc::pollfd {
            fd: watch,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `poll` is a live pollfd on the stack; a zero timeout
        // returns at once.
        let polled = unsafe { libc::poll(&raw mut poll, 1, 0) };
        // SAFETY: closing the watched end, so the program never holds it.
        unsafe { libc::close(watch) };
        if polled != 0 {
            // SAFETY: the supervisor is gone or the poll failed; _exit ends
            // pid 1, and the kernel ends the namespace with it.
            unsafe { libc::_exit(1) };
        }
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
        // SAFETY: as above; the data is a NUL-terminated option string.
        check(unsafe {
            libc::mount(
                self.proc_type.as_ptr(),
                self.proc_target.as_ptr(),
                self.proc_type.as_ptr(),
                libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
                self.proc_data.as_ptr().cast(),
            )
        })?;
        self.ruleset.map_or(Ok(()), |(ruleset, access)| {
            landlock::allow_directory(ruleset, &self.proc_target, access)
        })
    }

    fn supervise(&self, first: libc::pid_t, held: RawFd) -> ! {
        // Why: the supervisor stays outside every restriction pid 1 takes on;
        // it holds no descriptor but `held` and only waits and forwards.
        close_all_but(held);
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
        close_all_but(-1);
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

pub(super) fn fork() -> io::Result<libc::pid_t> {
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

fn close_all_but(keep: RawFd) {
    let ranges = u32::try_from(keep).map_or([Some((0, u32::MAX)), None], |kept| {
        [
            kept.checked_sub(1).map(|last| (0, last)),
            kept.checked_add(1).map(|first| (first, u32::MAX)),
        ]
    });
    let mut failed = false;
    for (first, last) in ranges.into_iter().flatten() {
        // SAFETY: close_range with integer arguments; nothing here uses a
        // closed descriptor afterwards.
        failed |= unsafe { libc::syscall(libc::SYS_close_range, first, last, 0u32) } != 0;
    }
    if failed {
        for fd in (0..1024).filter(|fd| *fd != keep) {
            // SAFETY: closing a descriptor number that may not be open.
            unsafe { libc::close(fd) };
        }
    }
}
