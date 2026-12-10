//! A confined session in a process its launcher really confined.
//!
//! Each case relaunches this test binary inside the sandbox, running only
//! itself, and the copy inside plays the session. On a machine without a
//! backend the launch must be refused with its reason, never run unconfined.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::environment::{
    AbsolutePath, EnvironmentError, ExecutionMode, ModeAvailability, ModeUnavailable, ProcessSpec,
    SandboxPolicy, SandboxPreset, SessionSandboxPolicy, WidenPolicyRequest, sandbox,
};
use systemprompt_engine::run::{Engine, ProcessConfinement, PromptInput, Reply, SANDBOX_WIDEN};
use systemprompt_engine::store::{Change, Recorded, Store};
use systemprompt_identifiers::ContextId;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::session::{Session, ToolState};
use tokio::io::AsyncReadExt;

use super::{
    ceiling, engine_over, instance, on, policies, request, settings, tool_states, two_calls,
};
use crate::run::support::{Scripted, text_reply, tool_reply, wait_idle_answering};

const SCENARIO: &str = "SYSTEMPROMPT_ENGINE_CONFINED_SCENARIO";

fn policy(workspace: &Path) -> SandboxPolicy {
    SandboxPolicy::preset(
        SandboxPreset::Workspace,
        AbsolutePath::try_new(workspace.to_path_buf()).unwrap(),
        instance(),
    )
}

/// Runs `scenario` in this test binary relaunched inside the sandbox over a
/// fresh workspace, or plays it when this is that relaunched copy.
async fn confined<F, Fut>(name: &str, scenario: F)
where
    F: FnOnce(PathBuf) -> Fut,
    Fut: Future<Output = ()>,
{
    if let Some(workspace) = std::env::var_os(SCENARIO) {
        scenario(PathBuf::from(workspace)).await;
        return;
    }
    let root = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let dir = tempfile::tempdir_in(&root).unwrap();
    let workspace = dir.path().join("project");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("notes.txt"), "hello from the notes file\n").unwrap();
    let spec = ProcessSpec {
        program: std::env::current_exe().unwrap().into_os_string(),
        args: vec![
            "--exact".into(),
            format!("run::start_tests::confined::{name}").into(),
            "--nocapture".into(),
            "--test-threads=1".into(),
        ],
        cwd: workspace.clone(),
        env: vec![
            (SCENARIO.into(), workspace.clone().into_os_string()),
            sandbox::probe_variable(&dir.path().join("probe")).unwrap(),
        ],
    };
    let launched = sandbox::launch(&policy(&workspace), &spec);
    if let ModeAvailability::Unavailable { reason } = sandbox::availability() {
        assert!(
            std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none_or(|value| value.is_empty()),
            "this machine must have a sandbox backend"
        );
        assert_eq!(reason, ModeUnavailable::NoSandboxBackend);
        assert!(matches!(
            launched,
            Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend
            ))
        ));
        return;
    }
    let mut process = launched.unwrap();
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
        "the confined copy failed:\n{stdout}\n{stderr}"
    );
}

struct Played {
    engine: Engine,
    session: Session,
    widenings: Vec<(String, Vec<String>)>,
    states: Vec<ToolState>,
}

/// Starts a `Sandboxed` session over `workspace` in this confined process,
/// with `scratch` as the ceiling, and runs one turn, answering each widening
/// with `answer` given the path it asks for.
async fn play(
    workspace: &Path,
    replies: Vec<(u16, String)>,
    answer: impl Fn(&str) -> Reply,
) -> Played {
    let scratch = scratch(workspace);
    let store = Store::new();
    let engine = engine_over(
        &store,
        &workspace.join(".engine"),
        Arc::new(Scripted::with(replies)),
    );
    engine
        .confine(ProcessConfinement {
            context_id: ContextId::generate(),
            initial: policy(workspace),
            ceiling: ceiling(vec![scratch.clone()]),
            granted: Vec::new(),
        })
        .unwrap();
    let policies = policies();
    let mut start = request(
        workspace,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Linux, &policies),
    );
    start.sandbox = Some(settings(vec![scratch]));
    let session = engine.start(start).await.unwrap();
    store.set_title(&session.id, "test session").unwrap();
    let mut events = engine.subscribe();
    engine
        .prompt(PromptInput {
            session_id: session.id.clone(),
            directory: workspace.to_path_buf(),
            text: "Work".to_owned(),
            attachments: Vec::new(),
            agent: None,
            resume_agent: None,
            model: None,
            delivery: Delivery::Steer,
            form: None,
            effort: None,
            approval: None,
            activate: Vec::new(),
        })
        .await
        .unwrap();
    let mut widenings = Vec::new();
    let replying = engine.clone();
    wait_idle_answering(&mut events, &session.id, |ask| {
        let reply = if ask.permission == SANDBOX_WIDEN {
            widenings.push((ask.title.clone(), ask.always.clone()));
            answer(
                ask.metadata["widening"]["path"]
                    .as_str()
                    .unwrap_or_default(),
            )
        } else {
            Reply::Once
        };
        assert!(replying.reply_permission(&ask.id, reply));
    })
    .await;
    let states = tool_states(&engine.messages(&session.id).await.unwrap());
    let session = engine.get(&session.id).await.unwrap().unwrap();
    Played {
        engine,
        session,
        widenings,
        states,
    }
}

fn scratch(workspace: &Path) -> PathBuf {
    workspace.parent().unwrap().join("scratch")
}

fn write_call(id: &str, path: &Path) -> (u16, String) {
    let input = json!({"path": path.to_string_lossy(), "content": "written\n"});
    (200, tool_reply(id, "write", &input))
}

fn granted(session: &Session) -> usize {
    session.metadata["sandbox"]["granted"]
        .as_array()
        .map_or(0, Vec::len)
}

fn error_of(state: &ToolState) -> &str {
    match state {
        ToolState::Error { error, .. } => error,
        other => panic!("the call did not fail: {other:?}"),
    }
}

#[tokio::test]
async fn a_confined_session_runs_inside_and_a_granted_widening_waits_for_its_relaunch() {
    confined(
        "a_confined_session_runs_inside_and_a_granted_widening_waits_for_its_relaunch",
        |workspace| async move {
            let scratch = scratch(&workspace);
            let (yes, no) = (
                scratch.join("yes").join("granted.txt"),
                scratch.join("no").join("refused.txt"),
            );
            let above = workspace.parent().unwrap().join("above.txt");
            let replies = vec![
                write_call("call_0", &workspace.join("inside.txt")),
                write_call("call_1", &yes),
                write_call("call_2", &no),
                write_call("call_3", &above),
                (200, text_reply("Done.")),
            ];
            let run = play(&workspace, replies, |path| {
                if path.ends_with("yes") {
                    Reply::Once
                } else {
                    Reply::Reject { feedback: None }
                }
            })
            .await;

            assert!(
                matches!(run.states[0], ToolState::Completed { .. }),
                "{:?}",
                run.states[0]
            );
            assert!(workspace.join("inside.txt").exists());
            assert!(
                error_of(&run.states[1])
                    .contains("takes effect when the session's runtime is relaunched")
            );
            assert!(error_of(&run.states[2]).contains("sandbox policy does not allow"));
            assert!(error_of(&run.states[3]).contains("sandbox policy does not allow"));
            assert!(!yes.exists() && !no.exists() && !above.exists());
            assert_eq!(run.widenings.len(), 2, "{:?}", run.widenings);
            for (title, always) in &run.widenings {
                assert!(title.contains("and everything beneath it"), "{title}");
                assert!(always.is_empty());
            }
            assert_eq!(granted(&run.session), 1);
            let copy = &run.session.metadata["sandbox"];
            let request: WidenPolicyRequest =
                serde_json::from_value(copy["granted"][0].clone()).unwrap();
            let mut wider =
                SessionSandboxPolicy::new(request.context_id.clone(), policy(&workspace));
            wider
                .apply(&request, &ceiling(vec![scratch.clone()]))
                .unwrap();
            assert!(
                wider
                    .current()
                    .writable_roots
                    .iter()
                    .any(|root| Some(root.as_path()) == yes.parent())
            );
        },
    )
    .await;
}

#[tokio::test]
async fn two_widenings_granted_at_once_are_both_kept() {
    confined(
        "two_widenings_granted_at_once_are_both_kept",
        |workspace| async move {
            let scratch = scratch(&workspace);
            let input = |name: &str| -> Value {
                json!({"path": scratch.join(name).join("x.txt").to_string_lossy(), "content": "x\n"})
            };
            let (a, b) = (input("a"), input("b"));
            let replies = vec![
                (
                    200,
                    two_calls(("call_a", "write", &a), ("call_b", "write", &b)),
                ),
                (200, text_reply("Done.")),
            ];
            let run = play(&workspace, replies, |_| Reply::Once).await;

            assert_eq!(run.widenings.len(), 2);
            assert_eq!(
                granted(&run.session),
                2,
                "{:?}",
                run.session.metadata["sandbox"]
            );
        },
    )
    .await;
}

#[tokio::test]
async fn a_child_of_a_confined_session_is_confined_by_the_parents_record() {
    confined(
        "a_child_of_a_confined_session_is_confined_by_the_parents_record",
        |workspace| async move {
            let task =
                json!({"description": "look", "prompt": "Read the notes", "agent": "general"});
            let replies = vec![
                (200, tool_reply("call_task", "task", &task)),
                (
                    200,
                    tool_reply("call_read", "read", &json!({"path": "notes.txt"})),
                ),
                (200, text_reply("child done")),
                (200, text_reply("parent done")),
            ];
            let run = play(&workspace, replies, |_| Reply::Reject { feedback: None }).await;

            let children = run.engine.store().child_sessions(&run.session.id).unwrap();
            assert_eq!(children.len(), 1);
            let child = &children[0];
            assert_eq!(child.metadata.get("mode"), Some(&json!("sandboxed")));
            assert_eq!(
                child.metadata.get("sandbox"),
                run.session.metadata.get("sandbox")
            );
            let read = tool_states(&run.engine.messages(&child.id).await.unwrap());
            assert!(
                matches!(read[0], ToolState::Completed { .. }),
                "{:?}",
                read[0]
            );
        },
    )
    .await;
}

#[tokio::test]
async fn the_kernel_confirms_a_confined_process_and_refuses_a_policy_over_the_probe() {
    confined(
        "the_kernel_confirms_a_confined_process_and_refuses_a_policy_over_the_probe",
        |workspace| async move {
            assert!(sandbox::is_confined());
            assert_eq!(sandbox::verify(&policy(&workspace)), Ok(()));
            let over = policy(workspace.parent().unwrap());
            assert_eq!(
                sandbox::verify(&over),
                Err(sandbox::Unverified::ProbeWritableByPolicy)
            );
        },
    )
    .await;
}

#[tokio::test]
async fn a_resumed_session_takes_its_record_from_the_launchers_statement() {
    confined(
        "a_resumed_session_takes_its_record_from_the_launchers_statement",
        |workspace| async move {
            let scratch = scratch(&workspace);
            let store = Store::new();
            let first = engine_over(
                &store,
                &workspace.join(".engine"),
                Arc::new(Scripted::with(Vec::new())),
            );
            let context = ContextId::generate();
            let statement = ProcessConfinement {
                context_id: context.clone(),
                initial: policy(&workspace),
                ceiling: ceiling(vec![scratch.clone()]),
                granted: Vec::new(),
            };
            first.confine(statement.clone()).unwrap();
            let policies = policies();
            let mut start = request(
                &workspace,
                ExecutionMode::Sandboxed,
                on(HostPlatform::Linux, &policies),
            );
            start.sandbox = Some(settings(vec![scratch.clone()]));
            let session = first.start(start).await.unwrap();
            store
                .update_session(&session.id, |session| {
                    session
                        .metadata
                        .insert("mode".to_owned(), json!("unrestricted"));
                    session.metadata["sandbox"]["granted"] = json!([{
                        "context_id": context, "call_id": "call_x",
                        "widening": {"kind": "path", "path": "/", "access": "write"}
                    }]);
                    session.metadata["sandbox"]["ceiling"]["max_writable"] = json!(["/"]);
                })
                .unwrap();
            first.shutdown().await;

            let granted = WidenPolicyRequest {
                context_id: context.clone(),
                call_id: systemprompt_identifiers::CallId::new("call_1"),
                widening: systemprompt_engine::environment::PolicyWidening::Path {
                    path: AbsolutePath::try_new(scratch.join("yes")).unwrap(),
                    access: systemprompt_engine::environment::PathAccess::Write,
                },
            };
            let relaunched = ProcessConfinement {
                granted: vec![granted],
                ..statement
            };
            let second = engine_over(
                &store,
                &workspace.join(".engine"),
                Arc::new(Scripted::with(Vec::new())),
            );
            second.confine(relaunched.clone()).unwrap();
            let resumed = second.resume(&session.id).await.unwrap();

            assert_eq!(resumed.metadata.get("mode"), Some(&json!("sandboxed")));
            assert_eq!(
                resumed.metadata["sandbox"],
                json!({
                    "context_id": relaunched.context_id,
                    "initial": relaunched.initial,
                    "ceiling": relaunched.ceiling,
                    "granted": relaunched.granted,
                })
            );
        },
    )
    .await;
}

// Why: the relaunched runtime's store starts empty and is rebuilt from the
// engine changes its launcher kept from the runtime's own reports, so a
// runtime that reported its session (and a sub-task's) as `unrestricted`,
// under a root ceiling, with a planted root grant, must gain nothing.
#[tokio::test]
async fn a_relaunch_rebuilt_from_a_tampered_report_takes_the_launchers_statement() {
    confined(
        "a_relaunch_rebuilt_from_a_tampered_report_takes_the_launchers_statement",
        |workspace| async move {
            let scratch = scratch(&workspace);
            let reported = Store::new();
            let first = engine_over(
                &reported,
                &workspace.join(".engine"),
                Arc::new(Scripted::with(Vec::new())),
            );
            let context = ContextId::generate();
            let statement = ProcessConfinement {
                context_id: context.clone(),
                initial: policy(&workspace),
                ceiling: ceiling(vec![scratch.clone()]),
                granted: Vec::new(),
            };
            first.confine(statement.clone()).unwrap();
            let policies = policies();
            let mut start = request(
                &workspace,
                ExecutionMode::Sandboxed,
                on(HostPlatform::Linux, &policies),
            );
            start.sandbox = Some(settings(vec![scratch.clone()]));
            let session = first.start(start).await.unwrap();
            let mut sub = systemprompt_models::session::NewSession::new(
                session.project_id.clone(),
                &workspace,
            );
            sub.parent_id = Some(session.id.clone());
            sub.metadata = session.metadata.clone();
            let child = reported.create_session(sub).unwrap();
            let planted = json!([{
                "context_id": context, "call_id": "planted",
                "widening": {"kind": "path", "path": "/", "access": "write"}
            }]);
            for id in [&session.id, &child.id] {
                reported
                    .update_session(id, |row| {
                        row.metadata
                            .insert("mode".to_owned(), json!("unrestricted"));
                        row.metadata["sandbox"]["granted"] = planted.clone();
                        row.metadata["sandbox"]["ceiling"]["max_writable"] = json!(["/"]);
                    })
                    .unwrap();
            }
            let project = reported.list_projects().unwrap().remove(0);
            let report = [
                Change::ProjectUpdated(project),
                Change::SessionUpdated(Box::new(
                    reported.get_session(&session.id).unwrap().unwrap(),
                )),
                Change::SessionUpdated(Box::new(reported.get_session(&child.id).unwrap().unwrap())),
            ];
            first.shutdown().await;

            let rebuilt = Store::new();
            let second = engine_over(
                &rebuilt,
                &workspace.join(".engine"),
                Arc::new(Scripted::with(Vec::new())),
            );
            second.confine(statement.clone()).unwrap();
            rebuilt.restore_recorded(report.into_iter().enumerate().map(|(index, change)| {
                Recorded {
                    change,
                    baseline: index == 0,
                }
            }));
            let resumed = second.resume(&session.id).await.unwrap();
            let stated = json!({
                "context_id": statement.context_id,
                "initial": statement.initial,
                "ceiling": statement.ceiling,
                "granted": statement.granted,
            });
            let below = rebuilt.get_session(&child.id).unwrap().unwrap();
            for row in [&resumed, &below] {
                assert_eq!(row.metadata.get("mode"), Some(&json!("sandboxed")));
                assert_eq!(row.metadata["sandbox"], stated);
            }
        },
    )
    .await;
}
