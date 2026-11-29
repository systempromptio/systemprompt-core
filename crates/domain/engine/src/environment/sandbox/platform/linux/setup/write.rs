//! Writes the child makes between fork and exec: to a descriptor opened
//! before the fork, and to a file named by a path built before it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::CString;
use std::io;
use std::os::fd::RawFd;

use super::check;

pub(super) fn write_fd(fd: RawFd, contents: &[u8]) -> io::Result<()> {
    // SAFETY: write on a descriptor opened before the fork, from a live slice.
    let written = unsafe { libc::write(fd, contents.as_ptr().cast(), contents.len()) };
    if usize::try_from(written).ok() == Some(contents.len()) {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub(super) fn write_file(path: &CString, contents: &[u8]) -> io::Result<()> {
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
