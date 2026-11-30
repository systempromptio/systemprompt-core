//! What the forked child does before it runs its program: a user, network
//! and mount namespace of its own, loopback up, the name file that points
//! allowlisted hosts at loopback, one listening socket per destination handed
//! back to the launcher, a pid namespace with its own `/proc` where the
//! kernel allows one (`pidns`), the process limits, the system-call filter, and
//! last the Landlock restriction, after which none of this can be changed
//! again. A child given a cgroup joins it first, so everything it starts is
//! counted there.
//!
//! Everything is prepared in the launcher; the child only makes system calls
//! on memory that already exists, because it runs between fork and exec and
//! may not allocate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![expect(
    unsafe_code,
    reason = "the namespace, mount, socket and limit set-up runs between fork and exec through \
              raw system calls, and handing descriptors back needs SCM_RIGHTS"
)]

use std::ffi::CString;
use std::io;
use std::net::SocketAddrV4;
use std::os::fd::{FromRawFd as _, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use super::{landlock, seccomp};
use crate::environment::policy::ProcessLimits;

mod fds;
mod limits;
mod pidns;
mod probe;
mod write;
pub(super) use fds::receive_fds;
use fds::send_fds;
use pidns::{PidNamespace, SUPERVISORS};
pub(super) use probe::available as pid_namespace_available;
use write::{write_fd, write_file};

pub(super) const MAX_ROUTES: usize = 64;
const CONTROL_WORDS: usize = 64;
const NAMESPACES: libc::c_int = libc::CLONE_NEWUSER | libc::CLONE_NEWNET | libc::CLONE_NEWNS;

fn cstring(text: &[u8]) -> io::Result<CString> {
    CString::new(text).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub(super) fn socket_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds: [RawFd; 2] = [0; 2];
    // SAFETY: `fds` has room for the two descriptors the call writes.
    check(unsafe {
        libc::socketpair(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
            0,
            fds.as_mut_ptr(),
        )
    })?;
    // SAFETY: both descriptors are new and owned by nothing else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

pub(super) struct Setup {
    setgroups: CString,
    uid_map: CString,
    gid_map: CString,
    uid_line: Vec<u8>,
    gid_line: Vec<u8>,
    root: CString,
    hosts: Option<(CString, CString)>,
    routes: Vec<libc::sockaddr_in>,
    listeners: Vec<RawFd>,
    handback: RawFd,
    limits: ProcessLimits,
    ruleset: RawFd,
    filter: Option<Vec<libc::sock_filter>>,
    cgroup_procs: Option<RawFd>,
    pid: Option<PidNamespace>,
}

pub(super) struct Confinement {
    pub(super) ruleset: RawFd,
    pub(super) cgroup_procs: Option<RawFd>,
    pub(super) pid_namespace: bool,
    pub(super) handled: u64,
}

impl Setup {
    pub(super) fn new(
        hosts: Option<&Path>,
        routes: &[SocketAddrV4],
        handback: RawFd,
        limits: ProcessLimits,
        confinement: &Confinement,
    ) -> io::Result<Self> {
        // SAFETY: getuid and getgid cannot fail and touch no memory.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        let hosts = match hosts {
            Some(file) => Some((
                cstring(file.as_os_str().as_bytes())?,
                cstring(b"/etc/hosts")?,
            )),
            None => None,
        };
        let routes = routes
            .iter()
            .map(|addr| libc::sockaddr_in {
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: addr.port().to_be(),
                sin_addr: libc::in_addr {
                    s_addr: u32::from(*addr.ip()).to_be(),
                },
                sin_zero: [0; 8],
            })
            .collect::<Vec<_>>();
        Ok(Self {
            setgroups: cstring(b"/proc/self/setgroups")?,
            uid_map: cstring(b"/proc/self/uid_map")?,
            gid_map: cstring(b"/proc/self/gid_map")?,
            uid_line: format!("{uid} {uid} 1\n").into_bytes(),
            gid_line: format!("{gid} {gid} 1\n").into_bytes(),
            root: cstring(b"/")?,
            hosts,
            listeners: vec![-1; routes.len()],
            routes,
            handback,
            limits: ProcessLimits {
                processes: limits.processes.map(|bound| {
                    bound.saturating_add(if confinement.pid_namespace {
                        SUPERVISORS
                    } else {
                        0
                    })
                }),
                ..limits
            },
            ruleset: confinement.ruleset,
            filter: seccomp::program(seccomp::Sockets::NoUnix)?,
            cgroup_procs: confinement.cgroup_procs,
            pid: confinement
                .pid_namespace
                .then(|| {
                    PidNamespace::new(Some((
                        confinement.ruleset,
                        landlock::READ & confinement.handled,
                    )))
                })
                .transpose()?,
        })
    }

    pub(super) fn run(&mut self) -> io::Result<()> {
        if let Some(procs) = self.cgroup_procs {
            write_fd(procs, b"0")?;
        }
        let mut flags = NAMESPACES;
        if self.pid.is_some() {
            flags |= libc::CLONE_NEWPID;
        }
        // SAFETY: unshare touches no memory; the child has one thread.
        check(unsafe { libc::unshare(flags) })?;
        write_file(&self.setgroups, b"deny")?;
        write_file(&self.uid_map, &self.uid_line)?;
        write_file(&self.gid_map, &self.gid_line)?;
        Self::loopback_up()?;
        if let Some((source, target)) = &self.hosts {
            self.bind_hosts(source, target)?;
        }
        self.listen()?;
        if let Some(pid) = &self.pid {
            pid.enter()?;
        }
        // SAFETY: prctl with integer arguments only.
        check(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) })?;
        self.install_filter()?;
        landlock::restrict_self(self.ruleset)?;
        if let Some(pid) = &self.pid {
            pid.start_program()?;
        }
        limits::apply(&self.limits)
    }

    fn install_filter(&mut self) -> io::Result<()> {
        let Some(filter) = self.filter.as_mut() else {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        };
        let program = libc::sock_fprog {
            len: u16::try_from(filter.len()).map_err(io::Error::other)?,
            filter: filter.as_mut_ptr(),
        };
        // SAFETY: `program` points at the filter built before the fork, alive
        // for the call; no_new_privs is already set.
        check(unsafe {
            libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                &raw const program,
                0,
                0,
            )
        })
    }

    fn loopback_up() -> io::Result<()> {
        // SAFETY: `ifreq` is plain data for which all zeroes is valid; built
        // on the stack, so nothing is allocated.
        let mut loopback: libc::ifreq = unsafe { std::mem::zeroed() };
        loopback.ifr_name[0] = b'l' as libc::c_char;
        loopback.ifr_name[1] = b'o' as libc::c_char;
        // SAFETY: a datagram socket only to carry the interface requests.
        let sock = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
        check(sock)?;
        // SAFETY: `loopback` is a live ifreq naming "lo"; the ioctls read and
        // write it in place.
        let result = unsafe {
            let got = libc::ioctl(sock, libc::SIOCGIFFLAGS, &raw mut loopback);
            if got < 0 {
                got
            } else {
                loopback.ifr_ifru.ifru_flags |= libc::IFF_UP as libc::c_short;
                libc::ioctl(sock, libc::SIOCSIFFLAGS, &raw const loopback)
            }
        };
        let error = io::Error::last_os_error();
        // SAFETY: closing the socket opened above.
        unsafe { libc::close(sock) };
        if result < 0 { Err(error) } else { Ok(()) }
    }

    fn bind_hosts(&self, source: &CString, target: &CString) -> io::Result<()> {
        // SAFETY: NUL-terminated strings that live for the call; null type and
        // data are allowed for a propagation change and a bind.
        check(unsafe {
            libc::mount(
                std::ptr::null(),
                self.root.as_ptr(),
                std::ptr::null(),
                libc::MS_REC | libc::MS_PRIVATE,
                std::ptr::null(),
            )
        })?;
        // SAFETY: as above.
        check(unsafe {
            libc::mount(
                source.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                libc::MS_BIND,
                std::ptr::null(),
            )
        })
    }

    fn listen(&mut self) -> io::Result<()> {
        for (route, slot) in self.routes.iter().zip(self.listeners.iter_mut()) {
            // SAFETY: socket, setsockopt, bind and listen on a descriptor this
            // loop owns, with a sockaddr_in built before the fork.
            unsafe {
                let sock = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
                check(sock)?;
                *slot = sock;
                let one: libc::c_int = 1;
                check(libc::setsockopt(
                    sock,
                    libc::SOL_SOCKET,
                    libc::SO_REUSEADDR,
                    (&raw const one).cast(),
                    size_of::<libc::c_int>() as libc::socklen_t,
                ))?;
                check(libc::bind(
                    sock,
                    std::ptr::from_ref(route).cast(),
                    size_of::<libc::sockaddr_in>() as libc::socklen_t,
                ))?;
                check(libc::listen(sock, 128))?;
            }
        }
        send_fds(self.handback, &self.listeners)?;
        for fd in &self.listeners {
            // SAFETY: the launcher now holds its own copies.
            unsafe { libc::close(*fd) };
        }
        Ok(())
    }
}
