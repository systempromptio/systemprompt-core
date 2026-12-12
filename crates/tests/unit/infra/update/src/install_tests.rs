use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use systemprompt_update::install::translocation::{mount_point, original_in};
use systemprompt_update::install::{INSTALLER_UPDATE_ARGS, installer_command, replace};
use systemprompt_update::{InstallStrategy, Product, UpdateError, UpdateTarget};

#[test]
fn the_installer_update_strategy_runs_silently_and_relaunches() {
    let InstallStrategy::RunInstaller { args } = InstallStrategy::installer_update() else {
        panic!("the installer update strategy runs the installer");
    };
    assert_eq!(args, vec!["/S", "/UPDATE=1", "/RELAUNCH=1"]);
    assert_eq!(INSTALLER_UPDATE_ARGS, ["/S", "/UPDATE=1", "/RELAUNCH=1"]);
}

#[test]
fn the_installer_command_names_the_verified_setup_and_its_switches() {
    let setup = Path::new("updates").join("update-2.0.0-windows.exe");
    let InstallStrategy::RunInstaller { args } = InstallStrategy::installer_update() else {
        panic!("the installer update strategy runs the installer");
    };
    let command = installer_command(&setup, &args);
    assert_eq!(command.get_program(), setup.as_os_str());
    let passed: Vec<&OsStr> = command.get_args().collect();
    assert_eq!(
        passed,
        vec![
            OsStr::new("/S"),
            OsStr::new("/UPDATE=1"),
            OsStr::new("/RELAUNCH=1")
        ]
    );
}

#[test]
fn the_harness_installs_through_its_installer_only_on_windows() {
    let strategy = InstallStrategy::harness();
    assert_eq!(strategy.is_installer(), std::env::consts::OS == "windows");
    assert!(!InstallStrategy::native().is_installer());
}

#[test]
fn an_installer_target_is_never_updated_by_replacing_files() {
    let dir = tempfile::TempDir::new().expect("dir");
    let artifact = dir.path().join("setup.exe");
    let installed = dir.path().join("harness.exe");
    std::fs::write(&artifact, b"setup").expect("artifact");
    std::fs::write(&installed, b"old").expect("installed");
    let target = UpdateTarget {
        product: Product::Harness,
        version: "1.0.0".to_owned(),
        platform: "windows".to_owned(),
        base_url: "https://instance.example".to_owned(),
        channel: None,
        data_dir: PathBuf::from(dir.path()),
        binary_name: "harness".to_owned(),
        install: InstallStrategy::installer_update(),
    };
    let err = replace(&target, &artifact, installed.clone()).expect_err("installer only");
    assert!(matches!(err, UpdateError::InstallerOnly), "{err:?}");
    assert_eq!(std::fs::read(&installed).expect("read"), b"old");
}

#[test]
fn the_swap_strategy_replaces_the_destination_with_the_artifact() {
    let dir = tempfile::TempDir::new().expect("dir");
    let artifact = dir.path().join("download");
    let installed = dir.path().join("bridge.exe");
    std::fs::write(&artifact, b"new").expect("artifact");
    std::fs::write(&installed, b"old").expect("installed");
    let target = UpdateTarget {
        product: Product::Bridge,
        version: "1.0.0".to_owned(),
        platform: "windows".to_owned(),
        base_url: "https://instance.example".to_owned(),
        channel: None,
        data_dir: PathBuf::from(dir.path()),
        binary_name: "bridge".to_owned(),
        install: InstallStrategy::SwapBinary,
    };
    let result = replace(&target, &artifact, installed.clone()).expect("swap");
    assert_eq!(result, installed);
    assert_eq!(std::fs::read(&installed).expect("read"), b"new");
}

#[cfg(target_os = "linux")]
#[test]
fn a_tarball_installs_the_libraries_packed_beside_the_executable() {
    let dir = tempfile::TempDir::new().expect("dir");
    let packed = dir.path().join("pack").join("harness-2.0.0");
    let home = dir.path().join("bin");
    std::fs::create_dir_all(&packed).expect("pack");
    std::fs::create_dir_all(&home).expect("bin");
    for (name, bytes) in [
        ("harness", b"new".as_slice()),
        ("libpdfium.so", b"library"),
        ("README.txt", b"read me"),
    ] {
        std::fs::write(packed.join(name), bytes).expect("packed file");
    }
    let artifact = dir.path().join("download");
    let packing = std::process::Command::new("/usr/bin/tar")
        .arg("-czf")
        .arg(&artifact)
        .arg("-C")
        .arg(dir.path().join("pack"))
        .arg("harness-2.0.0")
        .status()
        .expect("tar");
    assert!(packing.success());
    let installed = home.join("harness");
    std::fs::write(&installed, b"old").expect("installed");
    let target = UpdateTarget {
        product: Product::Harness,
        version: "1.0.0".to_owned(),
        platform: "linux-x86_64".to_owned(),
        base_url: "https://instance.example".to_owned(),
        channel: None,
        data_dir: PathBuf::from(dir.path()),
        binary_name: "harness".to_owned(),
        install: InstallStrategy::Tarball,
    };
    replace(&target, &artifact, installed.clone()).expect("tarball");
    assert_eq!(std::fs::read(&installed).expect("read"), b"new");
    assert_eq!(
        std::fs::read(home.join("libpdfium.so")).expect("library"),
        b"library"
    );
    assert!(!home.join("README.txt").exists());
}

#[test]
fn relaunching_a_missing_program_is_a_relaunch_error() {
    let dir = tempfile::TempDir::new().expect("dir");
    let err = systemprompt_update::relaunch(&dir.path().join("not-installed"))
        .expect_err("nothing to start");
    assert!(matches!(err, UpdateError::Relaunch(_)), "{err:?}");
}

const TRANSLOCATED: &str =
    "/private/var/folders/gw/x/T/AppTranslocation/235EF7B8-1FB2-48C3-90F6-0765AABDD19A";

#[test]
fn a_translocated_bundle_names_its_mount() {
    let running = PathBuf::from(format!("{TRANSLOCATED}/d/systemprompt.io Canary.app"));
    assert_eq!(mount_point(&running), Some(Path::new(TRANSLOCATED)));
}

#[test]
fn a_bundle_in_place_is_not_translocated() {
    assert_eq!(
        mount_point(Path::new("/Applications/systemprompt.io Canary.app")),
        None
    );
    assert_eq!(mount_point(Path::new("/Users/me/d/Tool.app")), None);
}

#[test]
fn the_mount_table_names_the_bundle_a_translocated_app_was_opened_from() {
    let table = format!(
        "/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)\n\
         /Users/me/Downloads/Other.app on /private/var/folders/gw/x/T/AppTranslocation/0000 (nullfs, local, nodev, nosuid, read-only, nobrowse, mounted by me)\n\
         /Users/me/Downloads/systemprompt.io Canary.app on {TRANSLOCATED} (nullfs, local, nodev, nosuid, read-only, nobrowse, mounted by me)\n"
    );
    assert_eq!(
        original_in(&table, Path::new(TRANSLOCATED)),
        Some(PathBuf::from(
            "/Users/me/Downloads/systemprompt.io Canary.app"
        ))
    );
}

#[test]
fn a_mount_table_without_the_translocation_names_no_bundle() {
    let table = "/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)\n";
    assert_eq!(original_in(table, Path::new(TRANSLOCATED)), None);
}
