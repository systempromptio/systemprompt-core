//! Starting a session in an execution mode: availability, confinement, the
//! session's sandbox policy and its widening, child sessions, and isolated
//! working copies.

mod children;
mod confined;
mod fork;
mod kernel;
mod launcher;
#[cfg(unix)]
mod launcher_paths;
mod launcher_writers;
mod modes;
mod placement;
mod registry;
mod registry_move;
mod registry_overlap;
mod writers;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt_engine::config::{Layout, Paths};
use systemprompt_engine::environment::availability::{
    AdministratorModePolicy, AvailabilityInputs, HostPlatform, RuntimeSurface,
};
use systemprompt_engine::environment::{
    AbsolutePath, ExecutionMode, InstanceModePolicy, InstanceSandboxCeiling, ModeAvailability,
    NetworkDestination, ReadScope, SandboxPreset,
};
use systemprompt_engine::mcp::ClientInfo;
use systemprompt_engine::run::{
    Engine, EngineOptions, ExtensionSet, SandboxSettings, SessionIsolation, SessionStart,
};
use systemprompt_engine::store::Store;
use systemprompt_models::session::{MessageWithParts, PartBody, Session, ToolState};

use crate::run::support::{Harness, Scripted, TestGovernor, harness};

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

fn instance() -> NetworkDestination {
    NetworkDestination {
        host: "instance.example".to_owned(),
        port: 443,
    }
}

fn ceiling(writable: Vec<PathBuf>) -> InstanceSandboxCeiling {
    InstanceSandboxCeiling {
        max_writable: writable
            .into_iter()
            .map(|path| AbsolutePath::try_new(path).unwrap())
            .collect(),
        max_readable: ReadScope::Everything,
        destinations: Vec::new(),
    }
}

fn settings(writable: Vec<PathBuf>) -> SandboxSettings {
    SandboxSettings {
        preset: SandboxPreset::Workspace,
        instance: instance(),
        ceiling: ceiling(writable),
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

fn writing<'a>(directory: &Path, availability: AvailabilityInputs<'a>) -> SessionStart<'a> {
    SessionStart {
        writes: true,
        ..request(directory, ExecutionMode::Unrestricted, availability)
    }
}

fn idle() -> Harness {
    harness(
        Arc::new(TestGovernor::default()),
        Arc::new(Scripted::with(Vec::new())),
    )
}

/// An engine over a given store and data root, so a second one over the
/// same store is the first one restarted.
fn engine_over(store: &Store, root: &Path, transport: Arc<Scripted>) -> Engine {
    Engine::new(EngineOptions {
        paths: Paths {
            home: root.join("home"),
            data: root.join("data"),
            config: root.join("config"),
            cache: root.join("cache"),
            state: root.join("state"),
            tmp: root.join("tmp"),
        },
        layout: Layout::new(".harness", "harness.json"),
        store: store.clone(),
        governor: Arc::new(TestGovernor::default()),
        transport,
        client_info: ClientInfo::new("harness-test", "0"),
        search_path: Some(OsString::new()),
        path_ext: None,
        extensions: ExtensionSet::default(),
        lsp_client_name: None,
    })
    .unwrap()
}

fn isolation(session: &Session) -> SessionIsolation {
    session
        .metadata
        .get("isolation")
        .map(|value| serde_json::from_value(value.clone()).unwrap())
        .unwrap_or_default()
}

fn every_session(store: &Store) -> Vec<Session> {
    store
        .list_projects()
        .unwrap()
        .iter()
        .flat_map(|project| store.root_sessions(&project.id, true).unwrap())
        .collect()
}

fn tool_states(messages: &[MessageWithParts]) -> Vec<ToolState> {
    messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match &part.body {
            PartBody::Tool { state, .. } => Some((**state).clone()),
            _ => None,
        })
        .collect()
}

fn two_calls(first: (&str, &str, &Value), second: (&str, &str, &Value)) -> String {
    let entry = |index: u32, (id, name, arguments): (&str, &str, &Value)| {
        json!({"index": index, "id": id, "type": "function",
            "function": {"name": name, "arguments": arguments.to_string()}})
    };
    let call = json!({"choices": [{"index": 0, "delta": {"tool_calls": [
        entry(0, first), entry(1, second)
    ]}, "finish_reason": null}]});
    let finish = json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]});
    format!("data: {call}\n\ndata: {finish}\n\ndata: [DONE]\n\n")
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
        .env("GIT_CONFIG_NOSYSTEM", "1")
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
