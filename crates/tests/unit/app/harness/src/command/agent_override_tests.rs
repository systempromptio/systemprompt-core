//! The `remote` role's agent override: the `--agent-override-file` flag,
//! the one path it is read from, and the connection status line the role
//! writes from the engine's MCP status.

use std::path::{Path, PathBuf};

use systemprompt_engine::mcp::ServerStatus;
use systemprompt_harness::command::{
    Command, PUBLIC_ERROR_CHARS, UsageError, connection_status, parse, public_error,
    read_agent_override,
};
use systemprompt_models::sessions::{
    AGENT_OVERRIDE_FILE, AgentOverrideSpec, ConnectionState, ConnectionStatus, NameScope,
};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|argument| (*argument).to_owned()).collect()
}

const BASE: [&str; 7] = [
    "remote",
    "--instance",
    "https://demo.example",
    "--workspace",
    "/w",
    "--prompt",
    "p",
];

fn override_of(list: &[&str]) -> Option<PathBuf> {
    match parse(args(list)).unwrap() {
        Command::Remote(remote) => remote.agent_override,
        other => panic!("expected remote, got {other:?}"),
    }
}

#[test]
fn remote_names_the_file_its_agent_override_is_read_from() {
    assert_eq!(override_of(&BASE), None);
    let mut given = BASE.to_vec();
    given.extend(["--agent-override-file", "/d/agent-override.json"]);
    assert_eq!(
        override_of(&given),
        Some(PathBuf::from("/d/agent-override.json"))
    );
}

#[test]
fn run_does_not_take_an_agent_override_file() {
    let error = parse(args(&[
        "run",
        "--workspace",
        "/w",
        "--prompt",
        "p",
        "--agent-override-file",
        "/d/agent-override.json",
    ]))
    .unwrap_err();
    assert!(
        matches!(error, UsageError::UnknownArgument { .. }),
        "{error:?}"
    );
}

fn spec() -> AgentOverrideSpec {
    AgentOverrideSpec {
        prompt: Some("You sell.".to_owned()),
        model: Some("model-a".to_owned()),
        skills: Some(NameScope {
            allow: vec!["crm-pipeline".to_owned()],
            deny: Vec::new(),
        }),
        mcp_servers: None,
    }
}

fn written(root: &Path) -> PathBuf {
    let path = root.join(AGENT_OVERRIDE_FILE);
    std::fs::write(&path, spec().encode().unwrap()).unwrap();
    path
}

#[test]
fn the_override_is_read_from_the_data_root_file() {
    let root = tempfile::tempdir().unwrap();
    let path = written(root.path());
    assert_eq!(
        read_agent_override(&path, Some(root.path())).unwrap(),
        spec()
    );
}

#[test]
fn an_override_anywhere_else_is_refused_unread() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let path = written(elsewhere.path());
    for data_root in [Some(root.path()), None] {
        let error = read_agent_override(&path, data_root).unwrap_err();
        assert!(matches!(error, UsageError::Invalid { .. }), "{error:?}");
    }
    let renamed = root.path().join("other.json");
    std::fs::write(&renamed, spec().encode().unwrap()).unwrap();
    let error = read_agent_override(&renamed, Some(root.path())).unwrap_err();
    assert!(matches!(error, UsageError::Invalid { .. }), "{error:?}");
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_override_file_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let target = written(elsewhere.path());
    let link = root.path().join(AGENT_OVERRIDE_FILE);
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let error = read_agent_override(&link, Some(root.path())).unwrap_err();
    assert!(matches!(error, UsageError::Invalid { .. }), "{error:?}");
}

#[test]
fn an_override_that_does_not_decode_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(AGENT_OVERRIDE_FILE);
    std::fs::write(&path, b"{\"tools\": []}").unwrap();
    let error = read_agent_override(&path, Some(root.path())).unwrap_err();
    assert!(matches!(error, UsageError::Invalid { .. }), "{error:?}");
}

#[test]
fn each_engine_server_status_becomes_its_connection_status() {
    assert_eq!(
        connection_status("crm", &ServerStatus::Connected { tools: 7 }),
        ConnectionStatus {
            server: "crm".to_owned(),
            state: ConnectionState::Connected,
            tools: Some(7),
            error: None,
        }
    );
    let failed = connection_status(
        "crm",
        &ServerStatus::Failed {
            error: "refused".to_owned(),
        },
    );
    assert_eq!(failed.state, ConnectionState::Failed);
    assert_eq!(failed.error.as_deref(), Some("refused"));
    for (status, state) in [
        (ServerStatus::Connecting, ConnectionState::Connecting),
        (ServerStatus::Disabled, ConnectionState::Disabled),
        (ServerStatus::NeedsAuth, ConnectionState::NeedsAuth),
    ] {
        let line = connection_status("drive", &status);
        assert_eq!((line.state, line.tools, line.error), (state, None, None));
    }
}

#[test]
fn a_failed_connection_error_names_no_address() {
    let raw = "connect to https://user:secret@mcp.internal:8443/mcp failed:\n  refused (see file:///var/log/x)";
    let failed = connection_status(
        "crm",
        &ServerStatus::Failed {
            error: raw.to_owned(),
        },
    );
    let shown = failed.error.unwrap();
    assert_eq!(shown, "connect to failed: refused (see");
    assert!(!shown.contains("://"));
    assert!(!shown.contains("secret"));
}

#[test]
fn a_public_error_is_capped_in_characters() {
    let long = "é".repeat(PUBLIC_ERROR_CHARS * 2);
    let shown = public_error(&long);
    assert_eq!(shown.chars().count(), PUBLIC_ERROR_CHARS);
    assert_eq!(public_error("  plain   words  "), "plain words");
    assert_eq!(public_error("ftp://only"), "");
}
