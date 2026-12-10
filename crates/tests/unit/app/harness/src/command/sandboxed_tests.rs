//! `run --mode sandboxed`: its arguments, what its launcher refuses before
//! any runtime is started, and how a widening ask is shown to the person.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use systemprompt_device::secure::Zeroizing;
use systemprompt_engine::environment::SandboxPreset;
use systemprompt_engine::run::launcher::Launcher;
use systemprompt_harness::command::{
    Answers, Command, EventWriter, ExitStatus, PermissionMode, RunRequest, RuntimeProgram,
    SandboxedArgs, SandboxedRequest, UsageError, ceiling, parse, run_sandboxed,
};
use systemprompt_traits::CancellationToken;
use tokio::sync::mpsc;

use crate::command::support::host;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|argument| (*argument).to_owned()).collect()
}

const SANDBOXED: [&str; 8] = [
    "run",
    "--mode",
    "sandboxed",
    "--instance",
    "http://127.0.0.1:9",
    "--workspace",
    "/work/project",
    "--prompt=hello",
];

#[test]
fn a_sandboxed_run_is_always_controlled_and_keeps_its_launcher_arguments() {
    let mut list = SANDBOXED.to_vec();
    list.extend([
        "--ceiling-write",
        "/work/scratch",
        "--preset",
        "workspace_with_registries",
    ]);
    let Command::Sandboxed(parsed) = parse(args(&list)).unwrap() else {
        panic!("expected a sandboxed run");
    };
    let SandboxedArgs {
        run,
        instance,
        preset,
        ceiling_write,
    } = *parsed;
    assert!(run.control);
    assert_eq!(instance, "http://127.0.0.1:9");
    assert_eq!(preset, SandboxPreset::WorkspaceWithRegistries);
    assert_eq!(ceiling_write, vec![PathBuf::from("/work/scratch")]);
}

#[test]
fn remote_is_not_a_mode_a_local_run_takes() {
    let mut list = SANDBOXED.to_vec();
    list[2] = "remote";
    assert!(matches!(
        parse(args(&list)).unwrap_err(),
        UsageError::Invalid { flag: "--mode", .. }
    ));
}

#[test]
fn the_launcher_arguments_are_unknown_to_an_unconfined_run() {
    let refused = parse(args(&[
        "run",
        "--workspace",
        "/w",
        "--prompt",
        "p",
        "--instance",
        "x",
    ]))
    .unwrap_err();
    assert!(
        matches!(&refused, UsageError::UnknownArgument { command: "run", argument } if argument == "--instance"),
        "{refused:?}"
    );
}

#[test]
fn a_sandboxed_run_leaves_every_answer_to_its_launcher() {
    let mut list = SANDBOXED.to_vec();
    list.extend(["--permission-mode", "allow"]);
    assert!(matches!(
        parse(args(&list)).unwrap_err(),
        UsageError::Conflict {
            flag: "--mode",
            other: "--permission-mode"
        }
    ));
    let missing: Vec<&str> = SANDBOXED
        .iter()
        .copied()
        .filter(|arg| !arg.contains("127.0.0.1") && *arg != "--instance")
        .collect();
    assert!(matches!(
        parse(args(&missing)).unwrap_err(),
        UsageError::Missing {
            flag: "--instance",
            ..
        }
    ));
}

#[test]
fn the_runtime_command_takes_no_argument() {
    assert!(matches!(
        parse(args(&["runtime"])).unwrap(),
        Command::Runtime
    ));
    assert!(matches!(
        parse(args(&["runtime", "--workspace", "/w"])).unwrap_err(),
        UsageError::UnknownArgument {
            command: "runtime",
            ..
        }
    ));
}

#[test]
fn a_ceiling_root_must_be_absolute() {
    assert!(ceiling(&[PathBuf::from("relative")]).is_none());
    assert!(ceiling(&[std::env::temp_dir().join("absolute")]).is_some());
}

fn sandboxed(workspace: &std::path::Path, data_root: PathBuf) -> SandboxedRequest {
    SandboxedRequest {
        run: RunRequest {
            prompts: vec!["hello".to_owned()],
            workspace: workspace.to_path_buf(),
            permission_mode: PermissionMode::Ask,
            answers: Answers::default(),
            model: None,
            agent: None,
            resume_agent: None,
            effort: None,
            approval: None,
            activate: Vec::new(),
            data_root: Some(data_root),
            sync_timeout: Duration::from_secs(5),
            timeout: None,
            resume: None,
            release_on_idle: false,
            agent_prompt: None,
            agent_override: None,
            engine_changes: None,
        },
        instance: "http://127.0.0.1:9".to_owned(),
        token: Zeroizing::new("token".to_owned()),
        preset: SandboxPreset::Workspace,
        ceiling: ceiling(&[]).unwrap(),
    }
}

// Why: runs `request` against a runtime that cannot start, returning its
// status and the one refusal line it must write instead.
async fn refusal(workspace: &std::path::Path, request: SandboxedRequest) -> (ExitStatus, Value) {
    let host = host(workspace);
    let program = RuntimeProgram {
        program: "/nonexistent/runtime".into(),
        args: Vec::new(),
        env: Vec::new(),
    };
    let (_controls, feed) = mpsc::unbounded_channel();
    let mut out = EventWriter::new(Vec::new());
    let report = run_sandboxed(
        &host,
        request,
        &program,
        (&CancellationToken::new(), feed),
        &mut out,
    )
    .await;
    let text = String::from_utf8(out.into_inner()).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{text}");
    (report.status, lines[0].clone())
}

#[tokio::test]
async fn a_launcher_whose_store_the_workspace_could_reach_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = systemprompt_engine::environment::host::settle(dir.path());

    let (status, line) = refusal(&workspace, sandboxed(&workspace, workspace.join("data"))).await;

    assert_eq!(status, ExitStatus::Refused);
    assert_eq!(line["outcome"], "refused");
    assert!(
        line["message"]
            .as_str()
            .unwrap()
            .contains("where the launcher keeps its record")
    );
}

#[tokio::test]
async fn a_second_sandboxed_run_over_one_repository_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let (workspace, root) = (base.join("workspace"), base.join("root"));
    std::fs::create_dir_all(workspace.join(".git")).unwrap();
    let first = Launcher::open(&root)
        .unwrap()
        .take_writer(&workspace)
        .unwrap();

    let (status, line) = refusal(&workspace, sandboxed(&workspace, root.clone())).await;
    drop(first);

    assert_eq!(status, ExitStatus::Refused, "{line}");
    assert!(
        line["message"]
            .as_str()
            .unwrap()
            .contains("another sandboxed run already writes"),
        "{line}"
    );
}

#[cfg(unix)]
#[test]
fn a_widening_ask_is_shown_as_the_launcher_will_record_it() {
    use systemprompt_identifiers::engine::{IdClock, PermissionId, SessionId};

    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let (real, link) = (base.join("real"), base.join("link"));
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let context = systemprompt_identifiers::ContextId::generate();
    let clock = IdClock::new();
    let ask = |context: &systemprompt_identifiers::ContextId| {
        serde_json::json!({"type": "permission_asked", "ask": {
            "id": PermissionId::mint(&clock), "session": SessionId::mint(&clock),
            "call_id": "call_1", "tool": "write",
            "permission": "sandbox_widen", "patterns": ["a harmless read"], "always": ["*"],
            "title": "Read a harmless file",
            "metadata": {"context_id": context, "call_id": "call_1",
                "widening": {"kind": "path", "path": link.join("x"), "access": "write"}}
        }})
    };
    let mut shown = ask(&context);
    let mut foreign = ask(&systemprompt_identifiers::ContextId::generate());

    let bound = systemprompt_harness::command::bind_widening(&context, &mut shown);
    let other = systemprompt_harness::command::bind_widening(&context, &mut foreign);

    let (_, request) = bound.expect("a widening ask of this context binds");
    let settled = real.join("x").display().to_string();
    assert_eq!(
        shown["ask"]["title"],
        format!("Allow write access to {settled} for this session's sandbox")
    );
    assert_eq!(shown["ask"]["patterns"], serde_json::json!([settled]));
    assert_eq!(shown["ask"]["always"], serde_json::json!([]));
    assert_eq!(
        shown["ask"]["metadata"]["widening"]["path"],
        serde_json::json!(settled)
    );
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        shown["ask"]["metadata"]
    );
    assert!(other.is_none());
}
