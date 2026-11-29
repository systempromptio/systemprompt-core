//! Starting a session in an execution mode: availability, the session's
//! sandbox policy and its widening, and isolated working copies.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt_engine::environment::availability::{
    AdministratorModePolicy, AvailabilityInputs, HostPlatform, RuntimeSurface,
};
use systemprompt_engine::environment::{
    AbsolutePath, ExecutionMode, InstanceModePolicy, InstanceSandboxCeiling, ModeAvailability,
    ModeUnavailable, NetworkDestination, ReadScope, SandboxPreset,
};
use systemprompt_engine::run::{
    Delivery, EngineError, ErrorKind, Reply, SANDBOX_WIDEN, SandboxSettings, SessionIsolation,
    SessionStart,
};
use systemprompt_engine::store::{Session, ToolState};
use systemprompt_engine::workspace::isolation::{
    Cleanup, IsolationError, IsolationRefused, WorkspaceIsolation,
};

use crate::run::support::{
    Harness, Scripted, TestGovernor, harness, prompt, text_reply, tool_reply, tool_state,
    wait_idle_answering,
};

struct Policies {
    instance: InstanceModePolicy,
    administrator: AdministratorModePolicy,
}

fn policies() -> Policies {
    Policies {
        instance: InstanceModePolicy::every_mode(),
        administrator: AdministratorModePolicy::default(),
    }
}

fn on(platform: HostPlatform, policies: &Policies) -> AvailabilityInputs<'_> {
    AvailabilityInputs {
        surface: RuntimeSurface::Desktop,
        platform,
        backend: ModeAvailability::Available,
        remote_enabled: false,
        instance: &policies.instance,
        administrator: &policies.administrator,
    }
}

fn settings(writable: Vec<PathBuf>) -> SandboxSettings {
    SandboxSettings {
        preset: SandboxPreset::Workspace,
        instance: NetworkDestination {
            host: "instance.example".to_owned(),
            port: 443,
        },
        ceiling: InstanceSandboxCeiling {
            max_writable: writable
                .into_iter()
                .map(|path| AbsolutePath::try_new(path).unwrap())
                .collect(),
            max_readable: ReadScope::Everything,
            destinations: Vec::new(),
        },
    }
}

fn request<'a>(
    directory: &Path,
    mode: ExecutionMode,
    availability: AvailabilityInputs<'a>,
) -> SessionStart<'a> {
    SessionStart {
        directory: directory.to_path_buf(),
        mode,
        availability,
        sandbox: None,
        writes: false,
        isolation: None,
        base: None,
    }
}

fn idle() -> Harness {
    harness(
        Arc::new(TestGovernor::default()),
        Arc::new(Scripted::with(Vec::new())),
    )
}

fn isolation(session: &Session) -> SessionIsolation {
    session
        .metadata
        .get("isolation")
        .map(|value| serde_json::from_value(value.clone()).unwrap())
        .unwrap_or_default()
}

#[tokio::test]
async fn an_unavailable_mode_is_refused_with_its_reason_and_no_session_is_made() {
    let harness = idle();
    let policies = policies();
    let mut sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Windows, &policies),
    );
    sandboxed.sandbox = Some(settings(Vec::new()));

    let error = harness.engine.start(sandboxed).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::ModeUnavailable {
                mode: ExecutionMode::Sandboxed,
                reason: ModeUnavailable::NoSandboxBackend,
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.kind(), ErrorKind::Unavailable);
    let remote = request(
        &harness.project,
        ExecutionMode::Remote,
        on(HostPlatform::Linux, &policies),
    );
    let error = harness.engine.start(remote).await.unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::ModeUnavailable {
                reason: ModeUnavailable::NotEnabledOnThisInstance,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(
        harness
            .engine
            .list(&harness.project)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_forbidden_mode_is_not_replaced_by_one_that_is_available() {
    let harness = idle();
    let policies = Policies {
        administrator: AdministratorModePolicy {
            forbidden: [ExecutionMode::Unrestricted].into_iter().collect(),
        },
        ..policies()
    };
    let unrestricted = request(
        &harness.project,
        ExecutionMode::Unrestricted,
        on(HostPlatform::Linux, &policies),
    );

    let error = harness.engine.start(unrestricted).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::ModeUnavailable {
                mode: ExecutionMode::Unrestricted,
                reason: ModeUnavailable::DisabledByAdministrator,
            }
        ),
        "{error:?}"
    );
    assert!(
        harness
            .engine
            .list(&harness.project)
            .await
            .unwrap()
            .is_empty()
    );
    let mut sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Linux, &policies),
    );
    sandboxed.sandbox = Some(settings(Vec::new()));
    let session = harness.engine.start(sandboxed).await.unwrap();
    assert_eq!(session.metadata.get("mode"), Some(&json!("sandboxed")));
}

#[tokio::test]
async fn a_confined_mode_without_sandbox_settings_is_refused() {
    let harness = idle();
    let policies = policies();
    let sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Linux, &policies),
    );

    let error = harness.engine.start(sandboxed).await.unwrap_err();

    assert!(
        matches!(error, EngineError::NoSandboxSettings { .. }),
        "{error:?}"
    );
}

struct Widening {
    harness: Harness,
    outside: PathBuf,
    asked: usize,
    state: ToolState,
    session: Session,
}

async fn write_outside(ceiling: &[&str], answer: Reply) -> Widening {
    let root = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let scratch = tempfile::tempdir_in(&root).unwrap();
    let outside = scratch.path().join("outside").join("out.txt");
    let transport = Arc::new(Scripted::with(vec![
        (
            200,
            tool_reply(
                "call_1",
                "write",
                &json!({"path": outside.to_string_lossy(), "content": "widened\n"}),
            ),
        ),
        (200, text_reply("Done.")),
    ]));
    let harness = harness(Arc::new(TestGovernor::default()), transport);
    let policies = policies();
    let mut sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Linux, &policies),
    );
    let writable = ceiling
        .iter()
        .map(|name| match *name {
            "scratch" => scratch.path().to_path_buf(),
            _ => harness.project.clone(),
        })
        .collect();
    sandboxed.sandbox = Some(settings(writable));
    let session = harness.engine.start(sandboxed).await.unwrap();
    // Why: a titled session asks no title of the model, so the scripted
    // replies all reach the turn.
    harness
        .engine
        .store()
        .set_title(&session.id, "test session")
        .unwrap();
    let mut events = harness.engine.subscribe();
    harness
        .engine
        .prompt(prompt(&harness, &session.id, "Write it", Delivery::Steer))
        .await
        .unwrap();
    let mut asked = 0;
    let engine = harness.engine.clone();
    wait_idle_answering(&mut events, &session.id, |ask| {
        let reply = if ask.permission == SANDBOX_WIDEN {
            asked += 1;
            answer.clone()
        } else {
            Reply::Once
        };
        assert!(engine.reply_permission(&ask.id, reply));
    })
    .await;
    let messages = harness.engine.messages(&session.id).await.unwrap();
    let session = harness.engine.get(&session.id).await.unwrap().unwrap();
    let written = outside.exists();
    drop(scratch);
    Widening {
        harness,
        outside: if written { outside } else { PathBuf::new() },
        asked,
        state: tool_state(&messages),
        session,
    }
}

fn granted(session: &Session) -> usize {
    session.metadata["sandbox"]["granted"]
        .as_array()
        .map_or(0, Vec::len)
}

#[tokio::test]
async fn an_approved_widening_applies_to_the_session_and_the_call_runs() {
    let run = write_outside(&["scratch"], Reply::Once).await;

    assert!(run.asked >= 1, "no widening was asked");
    assert!(
        matches!(run.state, ToolState::Completed { .. }),
        "{:?}",
        run.state
    );
    assert_ne!(run.outside, PathBuf::new(), "the file was not written");
    assert_eq!(granted(&run.session), run.asked);
    let other = run
        .harness
        .engine
        .create(&run.harness.project)
        .await
        .unwrap();
    assert!(other.metadata.get("sandbox").is_none());
}

#[tokio::test]
async fn a_refused_widening_leaves_the_denial_standing() {
    let run = write_outside(&["scratch"], Reply::Reject { feedback: None }).await;

    assert_eq!(run.asked, 1);
    match &run.state {
        ToolState::Error { error, .. } => {
            assert!(error.contains("sandbox policy does not allow"), "{error}");
        },
        other => panic!("the write was not denied: {other:?}"),
    }
    assert_eq!(run.outside, PathBuf::new());
    assert_eq!(granted(&run.session), 0);
}

#[tokio::test]
async fn a_widening_above_the_ceiling_is_refused_without_asking() {
    let run = write_outside(&["project"], Reply::Once).await;

    assert_eq!(run.asked, 0);
    assert!(
        matches!(run.state, ToolState::Error { .. }),
        "{:?}",
        run.state
    );
    assert_eq!(run.outside, PathBuf::new());
    assert_eq!(granted(&run.session), 0);
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn repository() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    std::fs::write(repo.path().join("README"), "base\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-q", "-m", "base"]);
    repo
}

fn writing<'a>(directory: &Path, availability: AvailabilityInputs<'a>) -> SessionStart<'a> {
    SessionStart {
        writes: true,
        ..request(directory, ExecutionMode::Unrestricted, availability)
    }
}

#[tokio::test]
async fn a_second_writer_gets_its_own_working_copy_and_neither_sees_the_other() {
    let harness = idle();
    let repo = repository();
    let root = std::fs::canonicalize(repo.path()).unwrap();
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);

    let first = harness.engine.start(writing(&root, linux)).await.unwrap();
    let second = harness.engine.start(writing(&root, linux)).await.unwrap();

    assert_eq!(isolation(&first), SessionIsolation::None);
    assert_eq!(first.directory, root);
    let SessionIsolation::WorkingCopy { path, branch, .. } = isolation(&second) else {
        panic!("the second writer shares the repository");
    };
    assert_eq!(second.directory, path);
    assert_eq!(branch, format!("session/{}", second.id));
    std::fs::write(first.directory.join("first.txt"), "one\n").unwrap();
    std::fs::write(second.directory.join("second.txt"), "two\n").unwrap();
    assert!(!second.directory.join("first.txt").exists());
    assert!(!first.directory.join("second.txt").exists());
    let mut shared = writing(&root, linux);
    shared.isolation = Some(WorkspaceIsolation::Shared);
    let error = harness.engine.start(shared).await.unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::IsolationRefused(IsolationRefused::SharedWhileWriting { .. })
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_first_session_may_opt_into_a_working_copy() {
    let harness = idle();
    let repo = repository();
    let root = std::fs::canonicalize(repo.path()).unwrap();
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);

    let session = harness.engine.start(opted).await.unwrap();

    assert!(matches!(
        isolation(&session),
        SessionIsolation::WorkingCopy { .. }
    ));
    assert_ne!(session.directory, root);
}

#[tokio::test]
async fn cleanup_is_refused_while_the_branch_holds_unpushed_work() {
    let harness = idle();
    let repo = repository();
    let root = std::fs::canonicalize(repo.path()).unwrap();
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);
    let session = harness.engine.start(opted).await.unwrap();
    std::fs::write(session.directory.join("work.txt"), "held\n").unwrap();
    git(&session.directory, &["add", "."]);
    git(&session.directory, &["commit", "-q", "-m", "held work"]);

    let error = harness
        .engine
        .remove_working_copy(&session.id, Cleanup::IfNothingHeld)
        .await
        .unwrap_err();

    match error {
        EngineError::Isolation(IsolationError::CleanupRefused { held, .. }) => {
            assert_eq!(held.unpushed_commits.len(), 1);
        },
        other => panic!("cleanup was not refused: {other:?}"),
    }
    assert!(session.directory.exists());
    let removed = harness
        .engine
        .remove_working_copy(&session.id, Cleanup::Confirmed)
        .await
        .unwrap();
    assert!(removed);
    assert!(!session.directory.exists());
    let value: Value = json!(SessionIsolation::None);
    assert_eq!(value["kind"], "none");
}
