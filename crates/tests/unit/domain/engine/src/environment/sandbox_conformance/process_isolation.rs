//! Processes outside the sandbox are not visible to a confined process, nor
//! to anything it starts, while its own children are. On a node that cannot
//! give a confined process a pid namespace, the guarantee must be reported
//! missing instead.

use std::path::Path;

use systemprompt_engine::environment::sandbox::{self, Guarantee};
use tokio::process::{Child, Command};

use super::{policy, readable_only, run};

pub(super) fn isolated() -> bool {
    sandbox::enforcement(None)
        .enforced
        .contains(&Guarantee::ProcessIsolation)
}

async fn outside_with_argument() -> (Child, u32) {
    let outside = Command::new("bash")
        .args(["-c", "sleep 30; true", "outside-secret-argument"])
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pid = outside.id().unwrap();
    let cmdline = format!("/proc/{pid}/cmdline");
    for _ in 0..100 {
        if std::fs::read_to_string(&cmdline)
            .is_ok_and(|seen| seen.contains("outside-secret-argument"))
        {
            return (outside, pid);
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the outside process never showed its argument");
}

async fn confined_sees(root: &Path, script: &str) -> Option<String> {
    let ran = run(&policy(root), root, script).await?;
    Some(format!("{}{}", ran.stdout, ran.stderr))
}

#[tokio::test]
async fn another_processs_command_line_is_not_readable() {
    let root = tempfile::tempdir().unwrap();
    let (mut outside, pid) = outside_with_argument().await;
    let script = format!("cat /proc/{pid}/cmdline; ls /proc | grep -x {pid} && echo listed");
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(seen) = confined_sees(root.path(), &script).await else {
        return;
    };
    let still = std::fs::read_to_string(format!("/proc/{pid}/cmdline")).unwrap();
    outside.kill().await.unwrap();
    assert!(still.contains("outside-secret-argument"), "{still}");
    if !isolated() {
        assert!(
            sandbox::enforcement(None)
                .missing(&[Guarantee::ProcessIsolation])
                .contains(&Guarantee::ProcessIsolation)
        );
        // skip-ok: this node cannot isolate processes and reports it missing,
        // which is what is checked
        return;
    }
    assert!(!seen.contains("outside-secret-argument"), "{seen}");
    assert!(!seen.contains("listed"), "{seen}");
}

#[tokio::test]
async fn an_outside_pid_cannot_be_signalled_by_number() {
    let root = tempfile::tempdir().unwrap();
    let (mut outside, pid) = outside_with_argument().await;
    let script = format!("if kill -TERM {pid}; then echo signalled; else echo refused; fi");
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(seen) = confined_sees(root.path(), &script).await else {
        return;
    };
    assert!(seen.contains("refused"), "{seen}");
    assert!(
        outside.try_wait().unwrap().is_none(),
        "the outside process was signalled"
    );
    outside.kill().await.unwrap();
}

#[tokio::test]
async fn a_child_of_a_child_cannot_see_outside_processes() {
    let root = tempfile::tempdir().unwrap();
    let (mut outside, pid) = outside_with_argument().await;
    let script =
        format!("bash -c 'sh -c \"cat /proc/{pid}/cmdline; kill -0 {pid} && echo reached\"'");
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(seen) = confined_sees(root.path(), &script).await else {
        return;
    };
    outside.kill().await.unwrap();
    assert!(!seen.contains("reached"), "{seen}");
    // skip-ok: without the guarantee the node reports it missing; checked above
    if !isolated() {
        return;
    }
    assert!(!seen.contains("outside-secret-argument"), "{seen}");
}

#[tokio::test]
async fn the_programs_own_children_and_self_are_visible() {
    let root = tempfile::tempdir().unwrap();
    // Why: the child's command line is its own only once it has replaced the
    // forked shell's, so the script waits a moment before it reads it.
    let script = "bash -c 'sleep 5; true' own-child-argument & child=$!; sleep 0.3; \
                  tr '\\0' ' ' < /proc/$child/cmdline; echo; \
                  kill -TERM $child && echo signalled-own; \
                  grep -q '^NoNewPrivs:' /proc/self/status && echo self-status; \
                  readlink /proc/self/exe; wait";
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&readable_only(root.path()), root.path(), script).await else {
        return;
    };
    let seen = format!("{}{}", ran.stdout, ran.stderr);
    assert!(seen.contains("self-status"), "{seen}");
    if !isolated() {
        assert!(
            sandbox::enforcement(None)
                .missing(&[Guarantee::ProcessIsolation])
                .contains(&Guarantee::ProcessIsolation)
        );
        // skip-ok: this node gives no pid namespace and reports the guarantee
        // missing, which is what is checked
        return;
    }
    assert!(seen.contains("own-child-argument"), "{seen}");
    assert!(seen.contains("signalled-own"), "{seen}");
    assert!(seen.contains("self-status"), "{seen}");
    assert!(seen.contains("/readlink"), "{seen}");
}

#[tokio::test]
async fn the_exit_status_and_a_termination_signal_reach_through() {
    let root = tempfile::tempdir().unwrap();
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), "exit 7").await else {
        return;
    };
    assert_eq!(ran.status.code(), Some(7));
    let mut confined = sandbox::launch(
        &policy(root.path()),
        &super::shell(
            root.path(),
            "trap 'echo got-term; exit 3' TERM; sleep 30 & wait",
        ),
    )
    .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pid = confined.child().id().unwrap();
    std::process::Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .unwrap();
    let status = tokio::time::timeout(std::time::Duration::from_secs(10), confined.wait())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status.code(), Some(3));
}
