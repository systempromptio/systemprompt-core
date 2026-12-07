//! The connection status wire: the role's `status` line, the connections
//! event the instance keeps in the session log, and the agent override spec
//! the launcher writes for a role.

use serde_json::{Value, json};
use systemprompt_models::sessions::{
    AgentOverrideSpec, CONNECTIONS_EVENT, ConnectionState, ConnectionStatus,
    MAX_CONNECTION_ERROR_BYTES, MAX_CONNECTIONS, NameScope, RemoteRoleLine, SessionConnections,
    SessionEventName,
};

fn failed() -> ConnectionStatus {
    ConnectionStatus {
        server: "crm".to_owned(),
        state: ConnectionState::Failed,
        tools: None,
        error: Some("connection refused".to_owned()),
    }
}

#[test]
fn the_status_line_names_every_connection_on_the_wire() {
    let wire = json!({
        "line": "status",
        "connections": [
            { "server": "systemprompt", "state": "connected", "tools": 4 },
            { "server": "crm", "state": "failed", "error": "connection refused" },
            { "server": "drive", "state": "needs_auth" },
        ],
    });
    let line: RemoteRoleLine = serde_json::from_value(wire.clone()).expect("decodes");
    let RemoteRoleLine::Status { connections } = &line else {
        panic!("expected a status line, got {line:?}");
    };
    assert_eq!(connections[1], failed());
    assert_eq!(connections[2].state, ConnectionState::NeedsAuth);
    assert_eq!(serde_json::to_value(&line).expect("encodes"), wire);
}

#[test]
fn every_connection_state_has_its_snake_case_name() {
    let names: Vec<Value> = [
        ConnectionState::Connecting,
        ConnectionState::Connected,
        ConnectionState::Failed,
        ConnectionState::Disabled,
        ConnectionState::NeedsAuth,
    ]
    .iter()
    .map(|state| serde_json::to_value(state).expect("encodes"))
    .collect();
    assert_eq!(
        names,
        vec![
            json!("connecting"),
            json!("connected"),
            json!("failed"),
            json!("disabled"),
            json!("needs_auth"),
        ]
    );
}

#[test]
fn the_connections_event_is_reserved_and_reads_back() {
    assert!(SessionEventName::is_reserved(CONNECTIONS_EVENT));
    let kept = SessionConnections {
        connections: vec![failed()],
    };
    let event = kept.event().expect("encodes");
    assert_eq!(SessionConnections::of_event(&event), Some(kept));
    let stored: Value = serde_json::to_value(&event).expect("encodes");
    let read = serde_json::from_value(stored).expect("decodes");
    assert_eq!(
        SessionConnections::of_event(&read).map(|read| read.connections.len()),
        Some(1)
    );
}

#[test]
fn an_agent_override_spec_round_trips_and_omits_what_is_unset() {
    let spec = AgentOverrideSpec {
        prompt: Some("You sell.".to_owned()),
        model: None,
        skills: Some(NameScope {
            allow: vec!["crm-pipeline".to_owned()],
            deny: Vec::new(),
        }),
        mcp_servers: Some(NameScope::default()),
    };
    let encoded = spec.encode().expect("encodes");
    let wire: Value = serde_json::from_slice(&encoded).expect("json");
    assert_eq!(
        wire,
        json!({
            "prompt": "You sell.",
            "skills": { "allow": ["crm-pipeline"], "deny": [] },
            "mcp_servers": { "allow": [], "deny": [] },
        })
    );
    assert_eq!(AgentOverrideSpec::decode(&encoded).expect("decodes"), spec);
    assert!(!spec.is_empty());
    assert!(AgentOverrideSpec::default().is_empty());
    assert_eq!(
        AgentOverrideSpec::decode(b"{}").expect("decodes"),
        AgentOverrideSpec::default()
    );
}

#[test]
fn an_agent_override_spec_refuses_a_field_it_does_not_know() {
    assert!(AgentOverrideSpec::decode(br#"{"tools": ["shell"]}"#).is_err());
}

#[test]
fn a_kept_status_is_capped_in_count_and_error_length() {
    let long = "é".repeat(MAX_CONNECTION_ERROR_BYTES);
    let mut connections = vec![failed(); MAX_CONNECTIONS + 10];
    connections[0].error = Some(long);
    let kept = SessionConnections { connections }.capped();
    assert_eq!(kept.connections.len(), MAX_CONNECTIONS);
    let error = kept.connections[0].error.as_deref().unwrap();
    assert!(error.len() <= MAX_CONNECTION_ERROR_BYTES);
    assert_eq!(error.len(), MAX_CONNECTION_ERROR_BYTES);
    assert!(error.chars().all(|c| c == 'é'));
    assert_eq!(
        kept.connections[1].error.as_deref(),
        Some("connection refused")
    );
}

#[test]
fn a_small_status_is_kept_as_it_is() {
    let small = SessionConnections {
        connections: vec![failed()],
    };
    assert_eq!(small.clone().capped(), small);
}
