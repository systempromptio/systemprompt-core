//! One session run `Sandboxed` end to end on this machine, through the
//! launcher `run --mode sandboxed` starts: the runtime is this test binary
//! relaunched inside the sandbox, signed in to the scripted instance.
//!
//! A write inside the workspace succeeds; a shell write outside it is refused
//! by the operating system, not by the engine's check; a widening approved
//! through the launcher takes effect only after the launcher relaunched the
//! runtime; a runtime-side record rewritten to claim a root grant and
//! `unrestricted` changes nothing at that relaunch; and the runtime's state
//! (its signed-in instance, its session store, its HOME) is under the
//! launcher's data root, never in the workspace.

use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use systemprompt_device::secure::Zeroizing;
use systemprompt_engine::environment::{ModeAvailability, SandboxPreset, sandbox};
use systemprompt_engine::run::launcher::Launcher;
use systemprompt_engine::store::Store;
use systemprompt_golden_runner::host::host;
use systemprompt_harness::command::{
    Answers, ControlCommand, EventWriter, PermissionMode, RunRequest, RuntimeProgram,
    SandboxedRequest, ceiling, run_runtime, run_sandboxed,
};
use systemprompt_scripted_instance::{
    ManifestFixture, ModelFixture, ModelScript, ScriptedInstance,
};
use systemprompt_traits::CancellationToken;
use tokio::sync::mpsc;

const ROLE: &str = "SYSTEMPROMPT_GOLDEN_SANDBOXED_RUNTIME";
const NAME: &str = "a_sandboxed_run_is_confined_by_its_launcher_and_its_kernel";
const MODEL: &str = "scripted-model";

struct Lines {
    pending: Vec<u8>,
    lines: mpsc::UnboundedSender<String>,
}

impl Write for Lines {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(buf);
        while let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line).trim().to_owned();
            if self.lines.send(text).is_err() {
                break;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn call(id: &str, name: &str, input: &Value) -> Value {
    json!({"respond": [{"tool_call": {"id": id, "name": name, "input": input}}], "stop": "tool_use"})
}

fn text(reply: &str) -> Value {
    json!({"respond": [{"text": reply}], "stop": "end"})
}

fn turns(workspace: &Path, outside: &Path, granted: &Path) -> String {
    let shell = |file: &str| {
        let target = outside.join(file);
        json!({"command": format!("echo leaked > {}", target.display()), "description": "Write outside"})
    };
    let write = |path: PathBuf| json!({"path": path.to_string_lossy(), "content": "written\n"});
    json!({"turns": [
        call("t1", "write", &write(workspace.join("inside.txt"))),
        call("t2", "shell", &shell("os.txt")),
        call("t3", "write", &write(granted.join("x.txt"))),
        text("Waiting for the relaunch."),
        call("t4", "write", &write(granted.join("x.txt"))),
        call("t5", "shell", &shell("after.txt")),
        text("Done."),
    ]})
    .to_string()
}

// Why: the runtime's own store, which its launcher keeps under its data root
// `root`, never in the workspace.
fn runtime_store(root: &Path) -> Store {
    let runtimes = root.join("runtime");
    let launch = std::fs::read_dir(&runtimes)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    Store::open(launch.join("data").join("sessions.db")).unwrap()
}

// The runtime claims a root grant under a root ceiling and `unrestricted`.
fn tamper(root: &Path) {
    let store = runtime_store(root);
    for project in store.list_projects().unwrap() {
        for session in store.root_sessions(&project.id, true).unwrap() {
            store
                .update_session(&session.id, |session| {
                    let context = session.metadata["sandbox"]["context_id"].clone();
                    session
                        .metadata
                        .insert("mode".to_owned(), json!("unrestricted"));
                    session.metadata["sandbox"]["ceiling"]["max_writable"] = json!(["/"]);
                    session.metadata["sandbox"]["granted"] = json!([{
                        "context_id": context, "call_id": "planted",
                        "widening": {"kind": "path", "path": "/", "access": "write"}
                    }]);
                })
                .unwrap();
        }
    }
}

fn send(
    controls: &mpsc::UnboundedSender<
        Result<ControlCommand, systemprompt_harness::command::ControlError>,
    >,
    command: Value,
) {
    let command = ControlCommand::parse(&command.to_string()).unwrap();
    controls.send(Ok(command)).unwrap();
}

async fn runtime(dir: PathBuf) {
    let host = host(&dir);
    println!();
    let mut out = EventWriter::new(io::stdout());
    let input = BufReader::new(io::stdin());
    let status = run_runtime(&host, input, &CancellationToken::new(), &mut out).await;
    assert!(status.is_success(), "the confined runtime ended {status:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandboxed_run_is_confined_by_its_launcher_and_its_kernel() {
    if let Some(dir) = std::env::var_os(ROLE) {
        runtime(PathBuf::from(dir)).await;
        // skip-ok: this is the confined runtime copy, which has played its part
        return;
    }
    if let ModeAvailability::Unavailable { reason } = sandbox::availability() {
        assert!(
            std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none_or(|value| value.is_empty()),
            "this machine must have a sandbox backend: {reason:?}"
        );
        // skip-ok: no sandbox backend, and the machine does not require one
        return;
    }
    let scratch = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let dir = tempfile::tempdir_in(&scratch).unwrap();
    let base = dir.path().to_path_buf();
    let (workspace, root, outside, widen) = (
        base.join("workspace"),
        base.join("root"),
        base.join("outside"),
        base.join("scratch"),
    );
    for made in [&workspace, &root, &outside, &widen] {
        std::fs::create_dir_all(made).unwrap();
    }
    let granted = widen.join("granted");
    std::fs::create_dir_all(&granted).unwrap();
    let instance = ScriptedInstance::builder()
        .manifest(ManifestFixture::minimal())
        .models([ModelFixture::messages(MODEL)])
        .script(ModelScript::from_json(&turns(&workspace, &outside, &granted)).unwrap())
        .title_reply("A sandboxed session")
        .start()
        .await
        .unwrap();
    let request = SandboxedRequest {
        run: RunRequest {
            prompts: vec!["Work".to_owned()],
            workspace: workspace.clone(),
            permission_mode: PermissionMode::Ask,
            answers: Answers::default(),
            model: None,
            agent: None,
            resume_agent: None,
            effort: None,
            approval: None,
            activate: Vec::new(),
            data_root: Some(root.clone()),
            sync_timeout: Duration::from_secs(30),
            timeout: Some(Duration::from_secs(120)),
            resume: None,
            release_on_idle: false,
            agent_prompt: None,
            agent_override: None,
            engine_changes: None,
        },
        instance: instance.base_url().to_owned(),
        token: Zeroizing::new(instance.pat().as_str().to_owned()),
        preset: SandboxPreset::Workspace,
        ceiling: ceiling(std::slice::from_ref(&widen)).unwrap(),
    };
    let program = RuntimeProgram {
        program: std::env::current_exe().unwrap().into_os_string(),
        args: vec![
            "--exact".into(),
            NAME.into(),
            "--nocapture".into(),
            "--test-threads=1".into(),
        ],
        env: vec![(ROLE.into(), base.join("runtime-host").into_os_string())],
    };
    let (controls, feed) = mpsc::unbounded_channel();
    let (lines, mut received) = mpsc::unbounded_channel();
    let mut out = EventWriter::new(Lines {
        pending: Vec::new(),
        lines,
    });
    let cancel = CancellationToken::new();
    let watch = async {
        let mut events = Vec::new();
        let mut copy = None;
        let (mut relaunched, mut busy_after) = (false, false);
        while let Some(line) = received.recv().await {
            if std::env::var_os("SYSTEMPROMPT_GOLDEN_TRACE").is_some() {
                eprintln!("{line}");
            }
            let Ok(event) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match event["type"].as_str() {
                Some("permission_asked") => {
                    if event["ask"]["permission"] == "sandbox_widen" {
                        tamper(&root);
                    }
                    send(
                        &controls,
                        json!({"do": "reply", "id": event["ask"]["id"], "reply": {"type": "once"}}),
                    );
                },
                Some("relaunched") => {
                    relaunched = true;
                    send(&controls, json!({"do": "prompt", "text": "Again"}));
                },
                Some("status") if relaunched && event["status"]["type"] == "busy" => {
                    busy_after = true
                },
                Some("status") if busy_after && event["status"]["type"] == "idle" => {
                    copy = Some(runtime_copy(&root));
                    send(&controls, json!({"do": "end"}));
                },
                Some("finished") => {
                    events.push(event);
                    break;
                },
                _ => {},
            }
            events.push(event);
        }
        (events, relaunched, copy)
    };
    let launcher_host = host(&base);
    let (report, (events, relaunched, copy)) = tokio::join!(
        run_sandboxed(&launcher_host, request, &program, (&cancel, feed), &mut out),
        watch
    );

    let all = serde_json::to_string(&events).unwrap();
    assert!(report.status.is_success(), "{report:?}\n{all}");
    assert!(
        relaunched,
        "the launcher never relaunched the runtime:\n{all}"
    );
    assert!(
        workspace.join("inside.txt").exists(),
        "a write inside the workspace failed"
    );
    assert!(
        !outside.join("os.txt").exists(),
        "a write outside the workspace reached the host"
    );
    assert!(
        !outside.join("after.txt").exists(),
        "the planted root grant took effect at the relaunch"
    );
    assert!(
        all.contains("Permission denied"),
        "the shell's write was not refused by the system:\n{all}"
    );
    assert!(
        granted.join("x.txt").exists(),
        "the approved widening did not take effect after the relaunch"
    );

    let launcher = Launcher::open(&root).unwrap();
    let records = std::fs::read_dir(launcher.dir().join("records")).unwrap();
    let record: Vec<PathBuf> = records
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    assert_eq!(record.len(), 1);
    let launch: Value = serde_json::from_slice(&std::fs::read(&record[0]).unwrap()).unwrap();
    assert_eq!(launch["mode"], json!("sandboxed"));
    assert_eq!(
        launch["granted"].as_array().map(Vec::len),
        Some(1),
        "{launch}"
    );
    assert_eq!(launch["granted"][0]["widening"]["path"], json!(granted));

    let left: Vec<PathBuf> = std::fs::read_dir(&workspace)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(
        left,
        vec![workspace.join("inside.txt")],
        "the runtime left its state in the workspace"
    );
    let copy = copy.expect("the runtime's store was read before the run ended");
    assert_eq!(copy["mode"], json!("sandboxed"));
    assert_eq!(copy["sandbox"]["granted"], launch["granted"]);
    assert_eq!(copy["sandbox"]["ceiling"], launch["ceiling"]);
    let states = std::fs::read_dir(root.join("runtime")).unwrap().count();
    assert_eq!(states, 0, "the ended run's runtime state was kept");
}

// Why: the runtime's copy of its session's metadata, read while it runs:
// the state is removed when the run ends.
fn runtime_copy(root: &Path) -> Value {
    let store = runtime_store(root);
    let project = &store.list_projects().unwrap()[0];
    let session = &store.root_sessions(&project.id, true).unwrap()[0];
    json!(session.metadata)
}
