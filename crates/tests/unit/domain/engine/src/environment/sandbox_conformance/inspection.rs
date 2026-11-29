//! A tool cannot read its confined runtime's memory or environment: the
//! runtime makes itself non-dumpable (`sandbox::forbid_inspection`) before
//! it holds a secret, so a tool it starts, of the same user and in the same
//! sandbox, fails to open `/proc/<runtime>/mem` and `/proc/<runtime>/environ`.
//! Here the runtime is this test binary run again inside the sandbox.

use systemprompt_engine::environment::{EnvironmentError, ModeAvailability, ProcessSpec, sandbox};
use tokio::io::AsyncReadExt;

use super::policy;

const ROLE: &str = "SYSTEMPROMPT_TEST_INSPECTED_RUNTIME";
const SECRET: &str = "SYSTEMPROMPT_TEST_RUNTIME_SECRET";

// Why: the confined copy: it keeps a secret in its environment, makes itself
// uninspectable as the runtime does, and lets a tool try to read it.
fn runtime_copy() {
    sandbox::forbid_inspection().unwrap();
    let parent = std::process::id();
    for file in ["mem", "environ"] {
        let script = format!(
            "if (exec 3< /proc/{parent}/{file}) 2>/dev/null; then echo read:{file}; \
             cat /proc/{parent}/{file} >> out 2>/dev/null; else echo refused:{file}; fi"
        );
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout).trim());
    }
}

#[tokio::test]
async fn a_tool_cannot_read_its_runtimes_memory_or_environment() {
    if std::env::var_os(ROLE).is_some() {
        runtime_copy();
        // skip-ok: this is the confined runtime copy, which has played its part
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let name = concat!(
        module_path!(),
        "::a_tool_cannot_read_its_runtimes_memory_or_environment"
    );
    let name = name.split_once("::").map_or(name, |(_, rest)| rest);
    let spec = ProcessSpec {
        program: std::env::current_exe().unwrap().into_os_string(),
        args: vec![
            "--exact".into(),
            name.into(),
            "--nocapture".into(),
            "--test-threads=1".into(),
        ],
        cwd: root.path().to_path_buf(),
        env: vec![(ROLE.into(), "1".into()), (SECRET.into(), "hunter2".into())],
    };
    let launched = sandbox::launch(&policy(root.path()), &spec);
    if let ModeAvailability::Unavailable { .. } = sandbox::availability() {
        assert!(std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none());
        assert!(matches!(launched, Err(EnvironmentError::Unavailable(_))));
        // skip-ok: no sandbox backend on this machine, and none is required
        return;
    }
    let mut confined = launched.unwrap();
    let child = confined.child();
    drop(child.stdin.take());
    let mut stdout = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .await
        .unwrap();
    confined.wait().await.unwrap();

    for file in ["mem", "environ"] {
        assert!(
            stdout.contains(&format!("refused:{file}")),
            "a tool read its runtime's {file}:\n{stdout}"
        );
    }
    let leaked = std::fs::read(root.path().join("out")).unwrap_or_default();
    assert!(!String::from_utf8_lossy(&leaked).contains("hunter2"));
}
