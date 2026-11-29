//! The Android container layout, the sealed-file credential store and the
//! install id, on the host with a temporary directory as the container.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use systemprompt_device::platform::DirsError;
use systemprompt_device::platform::android::{AppDirs, SealedFileStore, install_id};
use systemprompt_device::secure::{MemorySealer, SecureError, write_private};

type TestResult = Result<(), Box<dyn std::error::Error>>;

// Why: a container directory is an absolute path, and `/data` is not one on
// Windows; a drive prefix makes each one absolute on the host running the test.
const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

fn host(path: &str) -> PathBuf {
    PathBuf::from(format!("{ROOT}{path}"))
}

fn container(root: &Path) -> Result<AppDirs, DirsError> {
    AppDirs::new(
        root.join("files"),
        root.join("cache"),
        root.join("no_backup"),
    )
}

#[test]
fn a_relative_container_directory_is_refused() {
    let refused = AppDirs::new(PathBuf::from("files"), host("/c"), host("/n"));
    assert!(matches!(
        refused,
        Err(DirsError::NotAbsolute {
            variable: "Context.getFilesDir()"
        })
    ));
    let refused = AppDirs::new(host("/f"), host("/c"), PathBuf::from("n"));
    assert!(matches!(
        refused,
        Err(DirsError::NotAbsolute {
            variable: "Context.getNoBackupFilesDir()"
        })
    ));
}

#[test]
fn everything_lives_under_the_no_backup_directory() -> TestResult {
    let dirs = container(&host("/data/user/0/io.example.app"))?;
    let no_backup = host("/data/user/0/io.example.app/no_backup");
    assert_eq!(dirs.files(), host("/data/user/0/io.example.app/files"));
    assert_eq!(dirs.cache(), host("/data/user/0/io.example.app/cache"));
    assert_eq!(dirs.data_base(), no_backup);
    assert_eq!(dirs.credentials(), no_backup.join("credentials"));
    assert_eq!(dirs.install_id_file(), no_backup.join("install-id"));
    let entry = dirs.credential_file("service", "account");
    assert_eq!(entry.parent(), Some(dirs.credentials().as_path()));
    let name = entry
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("no file name")?;
    assert!(name.ends_with(".sealed"));
    assert_eq!(name.len(), 64 + ".sealed".len());
    assert!(!name.contains("service") && !name.contains("account"));
    Ok(())
}

#[test]
fn entries_whose_service_and_account_concatenate_alike_have_their_own_files() -> TestResult {
    let dirs = container(&host("/data/app"))?;
    assert_ne!(
        dirs.credential_file("ab", "c"),
        dirs.credential_file("a", "bc")
    );
    assert_eq!(
        dirs.credential_file("a", "bc"),
        dirs.credential_file("a", "bc")
    );
    Ok(())
}

#[test]
fn the_credential_store_keeps_only_ciphertext_and_round_trips() -> TestResult {
    let root = tempfile::tempdir()?;
    let dirs = container(root.path())?;
    let store = SealedFileStore::new(dirs.clone(), Arc::new(MemorySealer::for_tests()));
    assert!(store.load("svc", "acct")?.is_none());
    store.store("svc", "acct", b"sp_pat_secret")?;
    let on_disk = std::fs::read(dirs.credential_file("svc", "acct"))?;
    assert!(!on_disk.windows(13).any(|w| w == b"sp_pat_secret"));
    assert_eq!(
        store.load("svc", "acct")?.ok_or("absent")?.as_slice(),
        b"sp_pat_secret"
    );
    store.delete("svc", "acct")?;
    assert!(store.load("svc", "acct")?.is_none());
    store.delete("svc", "acct")?;
    Ok(())
}

#[test]
fn a_store_whose_sealer_cannot_open_keeps_the_ciphertext() -> TestResult {
    let root = tempfile::tempdir()?;
    let dirs = container(root.path())?;
    SealedFileStore::new(dirs.clone(), Arc::new(MemorySealer::for_tests()))
        .store("svc", "acct", b"x")?;
    let later = SealedFileStore::new(dirs.clone(), Arc::new(MemorySealer::disabled()));
    let opened = later.load("svc", "acct");
    assert!(opened.is_err_and(|error| error.keeps_ciphertext()));
    assert!(dirs.credential_file("svc", "acct").exists());
    Ok(())
}

#[test]
fn the_install_id_is_minted_once_and_then_read_back() -> TestResult {
    let root = tempfile::tempdir()?;
    let dirs = container(root.path())?;
    let first = install_id(&dirs)?;
    assert_eq!(first.as_str().len(), 36);
    assert_eq!(install_id(&dirs)?, first);
    assert_eq!(
        std::fs::read_to_string(dirs.install_id_file())?,
        first.as_str()
    );
    Ok(())
}

#[test]
fn a_damaged_install_id_file_is_refused_not_replaced() -> TestResult {
    let root = tempfile::tempdir()?;
    let dirs = container(root.path())?;
    std::fs::create_dir_all(dirs.no_backup())?;
    write_private(&dirs.install_id_file(), b"not an id")?;
    assert!(matches!(
        install_id(&dirs),
        Err(SecureError::Rejected { .. })
    ));
    assert_eq!(std::fs::read(dirs.install_id_file())?, b"not an id");
    Ok(())
}
