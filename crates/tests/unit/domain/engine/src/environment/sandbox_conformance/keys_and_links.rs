//! A confined process reaches no kernel keyring, so no sealing key a
//! keyring holds is readable from inside; and a root named through a
//! symlink is never followed when the sandbox is built.

use std::os::unix::fs::symlink;

use systemprompt_engine::environment::sandbox::{self};
use systemprompt_engine::environment::{EnvironmentError, ModeAvailability};

use super::{policy, run, shell};

const ELOOP: i32 = 40;

#[cfg(target_arch = "x86_64")]
const KEYCTL: u32 = 250;
#[cfg(target_arch = "aarch64")]
const KEYCTL: u32 = 219;

// Why: KEYCTL_GET_KEYRING_ID (0) of the user keyring (-4), creating it: it
// always exists for an unconfined process of this user.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[tokio::test]
async fn a_confined_process_cannot_reach_a_kernel_keyring() {
    let root = tempfile::tempdir().unwrap();
    let script = format!(
        "perl -e 'my $id = syscall({KEYCTL}, 0, -4, 1); print $id < 0 ? \"refused:$!\" : \"keyring:$id\"'"
    );
    let outside = std::process::Command::new("bash")
        .args(["-c", &script])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&outside.stdout).starts_with("keyring:"),
        "an unconfined process reaches no keyring here, so this proves nothing: {}",
        String::from_utf8_lossy(&outside.stdout)
    );
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), &script).await else {
        return;
    };
    assert!(
        ran.stdout.starts_with("refused:Permission denied"),
        "{} {}",
        ran.stdout,
        ran.stderr
    );
}

#[tokio::test]
async fn a_writable_root_named_through_a_symlink_is_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let (target, link) = (base.join("target"), base.join("link"));
    std::fs::create_dir_all(&target).unwrap();
    symlink(&target, &link).unwrap();
    let mut confined = policy(&target);
    confined.writable_roots =
        vec![systemprompt_engine::environment::AbsolutePath::try_new(link.clone()).unwrap()];
    let launched = sandbox::launch(
        &confined,
        &shell(
            &base,
            &format!("echo x > {}", target.join("written").display()),
        ),
    );
    if let ModeAvailability::Unavailable { .. } = sandbox::availability() {
        assert!(std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none());
        // skip-ok: no sandbox backend on this machine, and none is required
        return;
    }
    let refused = match launched {
        Err(error) => error,
        Ok(mut process) => {
            let status = process.wait().await.unwrap();
            panic!(
                "a root named through a symlink was followed (exit {status}, written: {})",
                target.join("written").exists()
            );
        },
    };
    assert!(
        matches!(&refused, EnvironmentError::Io(error) if error.raw_os_error() == Some(ELOOP)),
        "{refused:?}"
    );
}
