//! Passing file descriptors over the setup socket: `SCM_RIGHTS` sent by the
//! child and received by the parent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd, RawFd};

use super::CONTROL_WORDS;

pub(super) fn send_fds(socket: RawFd, fds: &[RawFd]) -> io::Result<()> {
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

pub(in super::super) fn receive_fds(socket: &OwnedFd, expected: usize) -> io::Result<Vec<OwnedFd>> {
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
