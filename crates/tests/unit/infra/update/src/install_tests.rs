use std::ffi::OsStr;
use std::path::{Path, PathBuf};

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

#[test]
fn relaunching_a_missing_program_is_a_relaunch_error() {
    let dir = tempfile::TempDir::new().expect("dir");
    let err = systemprompt_update::relaunch(&dir.path().join("not-installed"))
        .expect_err("nothing to start");
    assert!(matches!(err, UpdateError::Relaunch(_)), "{err:?}");
}
