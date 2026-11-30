//! What settling the git executable asks of the operating system: whether
//! a file or directory could be changed by this user.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

// Why: True unless `path` is owned by root and writable by no one else, or
// this user cannot write it. A path that cannot be read counts as writable.
#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "access(2) is called on a NUL-terminated copy of the path"
)]
pub(super) fn writable_by_user(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::MetadataExt as _;

    let Ok(meta) = std::fs::metadata(path) else {
        return true;
    };
    if meta.uid() == 0 && meta.mode() & 0o022 == 0 {
        return false;
    }
    let Ok(name) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    // SAFETY: `name` is a NUL-terminated string alive for the call.
    unsafe { libc::access(name.as_ptr(), libc::W_OK) == 0 }
}

#[cfg(not(unix))]
pub(super) fn writable_by_user(path: &Path) -> bool {
    std::fs::metadata(path).is_none_or(|meta| !meta.permissions().readonly())
}
