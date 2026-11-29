//! `run --mode sandboxed`: its arguments, and what its launcher refuses
//! before any runtime is started.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use systemprompt_device::secure::Zeroizing;
use systemprompt_engine::environment::SandboxPreset;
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
    assert!(ceiling(&[PathBuf::from("/absolute")]).is_some());
}

#[tokio::test]
async fn a_launcher_whose_store_the_workspace_could_reach_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = std::fs::canonicalize(dir.path()).unwrap();
    let host = host(&workspace);
    let request = SandboxedRequest {
        run: RunRequest {
            prompts: vec!["hello".to_owned()],
            workspace: workspace.clone(),
            permission_mode: PermissionMode::Ask,
            answers: Answers::default(),
            model: None,
            agent: None,
            data_root: Some(workspace.join("data")),
            sync_timeout: Duration::from_secs(5),
            timeout: None,
        },
        instance: "http://127.0.0.1:9".to_owned(),
        token: Zeroizing::new("token".to_owned()),
        preset: SandboxPreset::Workspace,
        ceiling: ceiling(&[]).unwrap(),
    };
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

    assert_eq!(report.status, ExitStatus::Refused);
    let text = String::from_utf8(out.into_inner()).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["outcome"], "refused");
    assert!(
        lines[0]["message"]
            .as_str()
            .unwrap()
            .contains("where the launcher keeps its record")
    );
}
