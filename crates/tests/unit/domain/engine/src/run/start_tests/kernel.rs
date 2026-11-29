//! The kernel, not a variable, says whether a process is confined.
//!
//! The copy this test starts has no-new-privileges set and the sandbox
//! marker in its environment, which is everything the draft took as proof of
//! confinement, and no sandbox at all.

use std::process::Command;

use systemprompt_engine::environment::{
    AbsolutePath, ProcessSpec, SandboxPolicy, SandboxPreset, sandbox,
};
use systemprompt_engine::run::{ConfinementRefused, EngineError, ProcessConfinement};
use systemprompt_identifiers::ContextId;

use super::{ceiling, idle, instance};

const SPOOF: &str = "SYSTEMPROMPT_ENGINE_SPOOFED_CONFINEMENT";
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
