//! What the writer registry asks of the operating system: the user's data
//! root from the user record (not from `HOME`, which a session can set), a
//! directory's identity, and owner-only directories.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "the user record is read through getpwuid_r into a buffer this function owns"
)]
fn home() -> Option<PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt as _;

    let mut buffer: Vec<libc::c_char> = vec![0; 16 * 1024];
    // SAFETY: `passwd` is plain data for which all zeroes is valid.
    let mut record: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is to live memory of the size passed; getuid
    // cannot fail.
    let status = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &raw mut record,
            buffer.as_mut_ptr(),
            buffer.len(),
            &raw mut found,
        )
    };
    if status != 0 || found.is_null() || record.pw_dir.is_null() {
        return None;
    }
    // SAFETY: getpwuid_r succeeded, so pw_dir points at a NUL-terminated
    // string inside `buffer`, which is still alive.
    let dir = unsafe { CStr::from_ptr(record.pw_dir) };
    let path = PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes()));
    path.is_absolute().then_some(path)
}

#[cfg(target_os = "macos")]
pub(super) fn data_root() -> Option<PathBuf> {
    home().map(|home| home.join("Library/Application Support/systemprompt"))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(super) fn data_root() -> Option<PathBuf> {
    home().map(|home| home.join(".local/share/systemprompt"))
}

#[cfg(not(unix))]
pub(super) fn data_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .map(|root| root.join("systemprompt"))
}

#[cfg(unix)]
pub(super) fn identity(meta: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt as _;
    (meta.dev(), meta.ino())
}

// Why: Windows exposes no stable file identity through std; the settled path
// alone keys a root there, and no sandbox backend exists there to write one.
#[cfg(not(unix))]
pub(super) const fn identity(_meta: &Metadata) -> (u64, u64) {
    (0, 0)
}

#[cfg(unix)]
pub(super) fn private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

// Why: Windows has no mode bits; the directory inherits the data root's ACL.
#[cfg(not(unix))]
pub(super) fn private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)
}
