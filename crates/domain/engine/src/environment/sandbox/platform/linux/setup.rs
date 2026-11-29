//! What the forked child does before it runs its program: a user, network
//! and mount namespace of its own, loopback up, the name file that points
//! allowlisted hosts at loopback, one listening socket per destination handed
//! back to the launcher, the process limits, the system-call filter, and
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
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use super::{landlock, seccomp};
use crate::environment::policy::ProcessLimits;

pub(super) const MAX_ROUTES: usize = 64;
const CONTROL_WORDS: usize = 64;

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
}

/// What the child restricts itself to: the Landlock ruleset, and the cgroup
/// whose `cgroup.procs` it writes itself into before anything else.
pub(super) struct Confinement {
    pub(super) ruleset: RawFd,
    pub(super) cgroup_procs: Option<RawFd>,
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
            limits,
            ruleset: confinement.ruleset,
            filter: seccomp::program()?,
            cgroup_procs: confinement.cgroup_procs,
        })
    }

    pub(super) fn run(&mut self) -> io::Result<()> {
        if let Some(procs) = self.cgroup_procs {
            write_fd(procs, b"0")?;
        }
        // SAFETY: unshare touches no memory; the child has one thread.
        check(unsafe {
            libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET | libc::CLONE_NEWNS)
        })?;
        write_file(&self.setgroups, b"deny")?;
        write_file(&self.uid_map, &self.uid_line)?;
        write_file(&self.gid_map, &self.gid_line)?;
        Self::loopback_up()?;
        if let Some((source, target)) = &self.hosts {
            self.bind_hosts(source, target)?;
        }
        self.listen()?;
        self.limit()?;
        // SAFETY: prctl with integer arguments only.
        check(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) })?;
        self.install_filter()?;
        landlock::restrict_self(self.ruleset)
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

    fn limit(&self) -> io::Result<()> {
        let bounds = [
            (libc::RLIMIT_NPROC, self.limits.processes.map(u64::from)),
            (libc::RLIMIT_AS, self.limits.memory_bytes),
            (libc::RLIMIT_CPU, self.limits.cpu_seconds),
        ];
        for (resource, bound) in bounds {
            if let Some(bound) = bound {
                let limit = libc::rlimit {
                    rlim_cur: bound,
                    rlim_max: bound,
                };
                // SAFETY: `limit` is a live rlimit for the call.
                check(unsafe { libc::setrlimit(resource, &raw const limit) })?;
            }
        }
        Ok(())
    }
}

fn write_fd(fd: RawFd, contents: &[u8]) -> io::Result<()> {
    // SAFETY: write on a descriptor opened before the fork, from a live slice.
    let written = unsafe { libc::write(fd, contents.as_ptr().cast(), contents.len()) };
    if usize::try_from(written).ok() == Some(contents.len()) {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn write_file(path: &CString, contents: &[u8]) -> io::Result<()> {
    // SAFETY: open, write and close on a NUL-terminated path and a live slice.
    unsafe {
        let fd = libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        check(fd)?;
        let written = libc::write(fd, contents.as_ptr().cast(), contents.len());
        let error = io::Error::last_os_error();
        libc::close(fd);
        if usize::try_from(written).ok() == Some(contents.len()) {
            Ok(())
        } else {
            Err(error)
        }
    }
}

fn send_fds(socket: RawFd, fds: &[RawFd]) -> io::Result<()> {
    let mut byte = [0u8; 1];
    let mut control = [0u64; CONTROL_WORDS];
    let payload = size_of_val(fds) as libc::c_uint;
    // SAFETY: the message, its one-byte buffer and its control buffer live
    // on this stack frame; the control buffer has room for MAX_ROUTES
    // descriptors, which the launcher enforces.
    unsafe {
        let mut iov = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &raw mut iov;
        message.msg_iovlen = 1;
        if !fds.is_empty() {
            message.msg_control = control.as_mut_ptr().cast();
            message.msg_controllen = libc::CMSG_SPACE(payload) as _;
            let header = libc::CMSG_FIRSTHDR(&raw const message);
            (*header).cmsg_level = libc::SOL_SOCKET;
            (*header).cmsg_type = libc::SCM_RIGHTS;
            (*header).cmsg_len = libc::CMSG_LEN(payload) as _;
            std::ptr::copy_nonoverlapping(
                fds.as_ptr().cast::<u8>(),
                libc::CMSG_DATA(header),
                payload as usize,
            );
        }
        if libc::sendmsg(socket, &raw const message, 0) < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) fn receive_fds(socket: &OwnedFd, expected: usize) -> io::Result<Vec<OwnedFd>> {
    let mut byte = [0u8; 1];
    let mut control = [0u64; CONTROL_WORDS];
    let mut fds = Vec::with_capacity(expected);
    // SAFETY: the message and its buffers live on this frame; each
    // descriptor read from the control data is new and owned here.
    unsafe {
        let mut iov = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &raw mut iov;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        #[cfg_attr(
            target_env = "gnu",
            expect(
                clippy::useless_conversion,
                reason = "msg_controllen is size_t on glibc and socklen_t on musl"
            )
        )]
        let control_len = size_of_val(&control).try_into().map_err(io::Error::other)?;
        message.msg_controllen = control_len;
        let flags = libc::MSG_DONTWAIT | libc::MSG_CMSG_CLOEXEC;
        if libc::recvmsg(socket.as_raw_fd(), &raw mut message, flags) < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut header = libc::CMSG_FIRSTHDR(&raw const message);
        while !header.is_null() {
            if (*header).cmsg_level == libc::SOL_SOCKET && (*header).cmsg_type == libc::SCM_RIGHTS {
                let data = libc::CMSG_DATA(header);
                #[cfg_attr(
                    target_env = "gnu",
                    expect(
                        clippy::useless_conversion,
                        reason = "cmsg_len is size_t on glibc and socklen_t on musl"
                    )
                )]
                let length = usize::try_from((*header).cmsg_len).map_err(io::Error::other)?;
                let bytes = length.saturating_sub(libc::CMSG_LEN(0) as usize);
                for index in 0..bytes / size_of::<RawFd>() {
                    let fd = std::ptr::read_unaligned(data.cast::<RawFd>().add(index));
                    fds.push(OwnedFd::from_raw_fd(fd));
                }
            }
            header = libc::CMSG_NXTHDR(&raw const message, header);
        }
    }
    if fds.len() == expected {
        Ok(fds)
    } else {
        Err(io::Error::other(format!(
            "the sandbox handed back {} of {expected} listening sockets",
            fds.len()
        )))
    }
}
