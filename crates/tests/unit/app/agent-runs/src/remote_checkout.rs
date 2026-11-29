//! A repository checkout that passes its bound is stopped with everything it
//! started: the clone leads a process group of its own, and the whole group
//! is killed and gone before the error is returned. The fake `git` here
//! starts a child that keeps writing into the workspace; once the bounded run
//! returns, that child is dead and the file it wrote no longer grows.

use std::path::Path;
use std::time::Duration;

use systemprompt_agent_runs::remote::run_bounded;
use systemprompt_agent_runs::{RemoteRuntimeConfig, RemoteStartError};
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
    let mut limits = RemoteRuntimeConfig::provisional(dir.path()).checkout;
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
    let mut limits = RemoteRuntimeConfig::provisional(dir.path()).checkout;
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
    let limits = RemoteRuntimeConfig::provisional(dir.path()).checkout;
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "exit 3"]);
    let status = run_bounded(command, dir.path(), &limits).await.unwrap();
    assert_eq!(status.code(), Some(3));
}
