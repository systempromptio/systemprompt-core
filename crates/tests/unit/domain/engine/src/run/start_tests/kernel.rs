//! The kernel, not a variable, says whether a process is confined.
//!
//! The first copy this file starts has no-new-privileges set and the sandbox
//! marker in its environment, which is everything the draft took as proof of
//! confinement, and no sandbox at all. The second is really confined, but by
//! a policy that also makes the launcher's probe writable: a confinement
//! wider than the one it states, which the probe must catch.

use std::process::Command;

use systemprompt_engine::environment::sandbox::Unverified;
use systemprompt_engine::environment::{
    AbsolutePath, ModeAvailability, ProcessSpec, SandboxPolicy, SandboxPreset, sandbox,
};
use systemprompt_engine::run::{ConfinementRefused, EngineError, ProcessConfinement};
use systemprompt_identifiers::ContextId;
use tokio::io::AsyncReadExt;

use super::{ceiling, idle, instance};

const SPOOF: &str = "SYSTEMPROMPT_ENGINE_SPOOFED_CONFINEMENT";
const WIDER: &str = "SYSTEMPROMPT_ENGINE_WIDER_CONFINEMENT";
const WIDER_NAME: &str =
    "run::start_tests::kernel::a_confinement_wider_than_the_one_it_states_is_not_believed";
const NAME: &str =
    "run::start_tests::kernel::a_process_that_only_claims_to_be_confined_is_not_believed";

fn spoofed() {
    let harness = idle();
    let policy = SandboxPolicy::preset(
        SandboxPreset::Workspace,
        AbsolutePath::try_new(harness.project.clone()).unwrap(),
        instance(),
    );
    assert!(!sandbox::is_confined());
    assert!(sandbox::verify(&policy).is_err());
    let error = harness
        .engine
        .confine(ProcessConfinement {
            context_id: ContextId::generate(),
            initial: policy,
            ceiling: ceiling(Vec::new()),
            granted: Vec::new(),
        })
        .unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                reason: ConfinementRefused::Unverified(_),
                ..
            }
        ),
        "{error:?}"
    );
    let spawned = sandbox::spawn_environment().spawn(&ProcessSpec {
        program: "true".into(),
        args: Vec::new(),
        cwd: harness.project.clone(),
        env: Vec::new(),
    });
    assert!(
        spawned.is_err(),
        "a server was started from a process that only claims confinement"
    );
}

#[tokio::test]
async fn a_process_that_only_claims_to_be_confined_is_not_believed() {
    if std::env::var_os(SPOOF).is_some() {
        spoofed();
        // skip-ok: this is the spoofed copy, which has played its part
        return;
    }
    let probe = tempfile::tempdir().unwrap();
    let (name, value) = sandbox::probe_variable(probe.path()).unwrap();
    let ran = Command::new("setpriv")
        .arg("--no-new-privs")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture", "--test-threads=1"])
        .env(SPOOF, "1")
        .env("SYSTEMPROMPT_SANDBOXED", "1")
        .env(name, value)
        .output();
    let Ok(out) = ran else {
        assert!(
            std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none_or(|value| value.is_empty()),
            "this machine must have setpriv to prove the kernel check"
        );
        // skip-ok: no setpriv here, and the machine does not require the check
        return;
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "the spoofed copy was believed:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn an_unconfined_process_is_not_confirmed() {
    assert!(!sandbox::is_confined());
}

fn preset(workspace: &std::path::Path) -> SandboxPolicy {
    SandboxPolicy::preset(
        SandboxPreset::Workspace,
        AbsolutePath::try_new(workspace.to_path_buf()).unwrap(),
        instance(),
    )
}

#[tokio::test]
async fn a_confinement_wider_than_the_one_it_states_is_not_believed() {
    if let Some(workspace) = std::env::var_os(WIDER) {
        let stated = preset(std::path::Path::new(&workspace));
        let verified = sandbox::verify(&stated);
        assert!(
            matches!(verified, Err(Unverified::FilesNotEnforced)),
            "a confinement that lets the probe be written was believed: {verified:?}"
        );
        // skip-ok: this is the confined copy, which has played its part
        return;
    }
    if let ModeAvailability::Unavailable { .. } = sandbox::availability() {
        assert!(
            std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none_or(|value| value.is_empty()),
            "this machine must have a sandbox backend"
        );
        // skip-ok: no sandbox backend, and the machine does not require one
        return;
    }
    let root = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let dir = tempfile::tempdir_in(&root).unwrap();
    let (workspace, probe) = (dir.path().join("project"), dir.path().join("probe"));
    std::fs::create_dir_all(&workspace).unwrap();
    let variable = sandbox::probe_variable(&probe).unwrap();
    let mut actual = preset(&workspace);
    actual
        .writable_roots
        .push(AbsolutePath::try_new(probe.clone()).unwrap());
    let spec = ProcessSpec {
        program: std::env::current_exe().unwrap().into_os_string(),
        args: vec![
            "--exact".into(),
            WIDER_NAME.into(),
            "--nocapture".into(),
            "--test-threads=1".into(),
        ],
        cwd: workspace.clone(),
        env: vec![(WIDER.into(), workspace.clone().into_os_string()), variable],
    };
    let mut process = sandbox::launch(&actual, &spec).unwrap();
    let child = process.child();
    drop(child.stdin.take());
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let (mut stdout, mut stderr) = (String::new(), String::new());
    let (read_out, read_err) = tokio::join!(
        out.read_to_string(&mut stdout),
        err.read_to_string(&mut stderr)
    );
    read_out.unwrap();
    read_err.unwrap();
    let status = process.wait().await.unwrap();
    assert!(
        status.success() && stdout.contains("1 passed"),
        "the wider confinement was believed:\n{stdout}\n{stderr}"
    );
}
