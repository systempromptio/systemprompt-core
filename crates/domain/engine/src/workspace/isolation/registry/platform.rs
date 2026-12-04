//! What the writer registry asks of the operating system: the user's data
//! root from the user record (not from `HOME`, which a session can set), a
//! directory's identity, and owner-only directories.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::File;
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
pub(super) fn identity(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(path)?;
    Ok((meta.dev(), meta.ino()))
}

#[cfg(unix)]
pub(super) fn file_identity(file: &File) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = file.metadata()?;
    Ok((meta.dev(), meta.ino()))
}

// Why: std exposes no file identity on stable Windows, and opening a
// directory needs FILE_FLAG_BACKUP_SEMANTICS; access 0 reads attributes only.
#[cfg(windows)]
pub(super) fn identity(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    file_identity(&file)
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "the volume serial number and file index are reachable only through the Win32 API"
)]
pub(super) fn file_identity(file: &File) -> io::Result<(u64, u64)> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    // SAFETY: `BY_HANDLE_FILE_INFORMATION` is plain data for which all zeroes
    // is valid.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is borrowed from `file`, open for this call, and
    // `info` is a live structure of the type the call writes.
    let status = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) };
    if status == 0 {
        return Err(io::Error::last_os_error());
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((u64::from(info.dwVolumeSerialNumber), index))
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
