//! A repository checkout that passes its bound is stopped with everything it
//! started: the clone leads a process group of its own, and the whole group
//! is killed and gone before the error is returned. The fake `git` here
//! starts a child that keeps writing into the workspace; once the bounded run
//! returns, that child is dead and the file it wrote no longer grows.
//!
//! The git steps that leave a checkout's patch are bounded the same way: a
//! step past its output bound or its deadline is killed with its whole group
//! and waited for before it fails. A checkout helper that leaves its process
//! group with `setsid` dies with the checkout's cgroup leaf; that case needs a
//! delegated cgroup v2 parent (`SYSTEMPROMPT_TEST_CGROUP_PARENT`) and is
//! skipped without one. To run it, start the tests in a scope systemd delegates
//! to the user and name that scope's own directory:
//!
//! ```text
//! systemd-run --user --scope -p Delegate=yes -- sh -c \
//!   'SYSTEMPROMPT_TEST_CGROUP_PARENT=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup) \
//!    cargo test -p systemprompt-agent-runs-tests remote_checkout'
//! ```
//!
//! The parent must be a cgroup v2 directory this user may create leaves in and
//! move processes into; the leaf needs no controller, only `cgroup.procs`
//! and `cgroup.kill` (or the per-process kill on a kernel before 5.14).

use std::path::Path;
use std::time::Duration;

use systemprompt_agent_runs::remote::{CheckoutLeaf, run_bounded, run_captured};
use systemprompt_agent_runs::{RemoteRuntimeConfig, RemoteStartError};
use systemprompt_identifiers::InstanceId;
use tokio::process::Command;

const FAKE_GIT: &str = r#"
( while :; do echo written >> "$1/grandchild.out"; sleep 0.05; done ) &
echo $! > "$1/grandchild.pid"
if [ -n "$2" ]; then head -c "$2" /dev/zero > "$1/pack"; fi
sleep 30
"#;

fn fake_git(workspace: &Path, grow_by: Option<u64>) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(FAKE_GIT)
        .arg("fake-git")
        .arg(workspace)
        .arg(grow_by.map(|bytes| bytes.to_string()).unwrap_or_default())
        .kill_on_drop(true);
    command
}

fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .status()
        .expect("run kill -0")
        .success()
}

async fn grandchild_pid(workspace: &Path) -> String {
    for _ in 0..100 {
        if let Ok(pid) = std::fs::read_to_string(workspace.join("grandchild.pid")) {
            if !pid.trim().is_empty() {
                return pid.trim().to_owned();
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the fake git never started its child");
}

async fn assert_nothing_writes(workspace: &Path, pid: &str) {
    assert!(
        !alive(pid),
        "the clone's child {pid} outlived the killed group"
    );
    let before = std::fs::metadata(workspace.join("grandchild.out")).map_or(0, |m| m.len());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after = std::fs::metadata(workspace.join("grandchild.out")).map_or(0, |m| m.len());
    assert_eq!(
        before, after,
        "nothing writes into the workspace after the kill"
    );
}

#[tokio::test]
async fn a_clone_past_its_timeout_is_killed_with_every_process_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let mut limits =
        RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout;
    limits.timeout = Duration::from_secs(1);
    let started = std::time::Instant::now();
    let refused = run_bounded(fake_git(&workspace, None), &workspace, &limits)
        .await
        .unwrap_err();
    assert!(
        matches!(refused, RemoteStartError::CheckoutTimedOut { seconds: 1 }),
        "{refused:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the kill did not wait out the clone"
    );
    let pid = grandchild_pid(&workspace).await;
    assert_nothing_writes(&workspace, &pid).await;
}

#[tokio::test]
async fn a_clone_past_its_size_bound_is_killed_with_every_process_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let mut limits =
        RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout;
    limits.max_bytes = 64 * 1024;
    let refused = run_bounded(fake_git(&workspace, Some(1024 * 1024)), &workspace, &limits)
        .await
        .unwrap_err();
    assert!(
        matches!(
            refused,
            RemoteStartError::CheckoutTooLarge {
                limit_bytes: 65_536
            }
        ),
        "{refused:?}"
    );
    let pid = grandchild_pid(&workspace).await;
    assert_nothing_writes(&workspace, &pid).await;
}

#[tokio::test]
async fn a_clone_that_ends_in_time_reports_its_status() {
    let dir = tempfile::tempdir().unwrap();
    let limits =
        RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout;
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "exit 3"]);
    let status = run_bounded(command, dir.path(), &limits).await.unwrap();
    assert_eq!(status.code(), Some(3));
}

const NOISY_STEP: &str = r#"
( while :; do echo written >> "$1/grandchild.out"; sleep 0.05; done ) &
echo $! > "$1/grandchild.pid"
if [ -n "$2" ]; then head -c "$2" /dev/zero; fi
sleep 30
"#;

fn patch_step(workspace: &Path, prints: Option<u64>) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(NOISY_STEP)
        .arg("patch-step")
        .arg(workspace)
        .arg(prints.map(|bytes| bytes.to_string()).unwrap_or_default())
        .kill_on_drop(true);
    command
}

#[tokio::test]
async fn a_patch_step_past_its_output_bound_is_killed_with_every_process_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    let refused = run_captured(
        patch_step(dir.path(), Some(64 * 1024)),
        1024,
        Duration::from_secs(20),
    )
    .await
    .unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::InvalidData, "{refused}");
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the oversized step was not waited out"
    );
    let pid = grandchild_pid(dir.path()).await;
    assert_nothing_writes(dir.path(), &pid).await;
}

#[tokio::test]
async fn a_patch_step_past_its_deadline_is_killed_with_every_process_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    let refused = run_captured(
        patch_step(dir.path(), None),
        1024 * 1024,
        Duration::from_millis(500),
    )
    .await
    .unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::TimedOut, "{refused}");
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the step was not stopped at its deadline"
    );
    let pid = grandchild_pid(dir.path()).await;
    assert_nothing_writes(dir.path(), &pid).await;
}

#[tokio::test]
async fn a_patch_step_that_ends_returns_its_output_and_status() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "printf patch; exit 2"]);
    let (out, status) = run_captured(command, 1024, Duration::from_secs(20))
        .await
        .unwrap();
    assert_eq!(out, b"patch");
    assert_eq!(status.code(), Some(2));
}

const ESCAPING_HELPER: &str = r#"
setsid sh -c 'echo $$ > "$0/grandchild.pid"; while :; do echo written >> "$0/grandchild.out"; sleep 0.05; done' "$1" &
sleep 30
"#;

#[tokio::test]
async fn a_checkout_helper_that_calls_setsid_dies_with_the_checkout_leaf() {
    let Some(parent) = std::env::var_os("SYSTEMPROMPT_TEST_CGROUP_PARENT") else {
        // skip-ok: a checkout leaf needs a cgroup v2 parent the operator
        // delegated; a plain directory has no kernel-made control files.
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let leaf = CheckoutLeaf::create(
        Path::new(&parent),
        &format!("checkout-setsid-{}", std::process::id()),
    )
    .expect("a leaf under the delegated parent");
    let mut command = leaf.run_in("/bin/sh");
    command
        .args(["-c", ESCAPING_HELPER, "escaping-git"])
        .arg(&workspace)
        .kill_on_drop(true);
    let mut limits =
        RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout;
    limits.timeout = Duration::from_secs(1);
    let refused = run_bounded(command, &workspace, &limits).await.unwrap_err();
    assert!(
        matches!(refused, RemoteStartError::CheckoutTimedOut { .. }),
        "{refused:?}"
    );
    leaf.kill_all().await;
    let pid = grandchild_pid(&workspace).await;
    assert_nothing_writes(&workspace, &pid).await;
}
