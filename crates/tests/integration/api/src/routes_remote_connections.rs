//! `GET /api/v1/sessions/{context_id}/connections` with the `Remote` runtime
//! mounted over a scripted role that reports its MCP connections: the owner
//! reads the state the role last reported, another user reads 404 as for an
//! unknown session, a role credential is refused, and a role that writes the
//! connections event itself as an AG-UI event has it dropped.

use anyhow::Result;
use chrono::Utc;
use http::StatusCode;
use serde_json::json;
use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    CONNECTIONS_EVENT, ConnectionState, ConnectionStatus, RemoteRoleLine, role_purpose,
};
use systemprompt_test_fixtures::seed_admin_credential;

use super::common::{empty_get, setup_ctx};
use super::routes_remote_sessions::{Mount, Transcript, mount_with, pending_call, send, started};

fn status(connections: Vec<ConnectionStatus>) -> RemoteRoleLine {
    RemoteRoleLine::Status { connections }
}

fn connected(server: &str, tools: u32) -> ConnectionStatus {
    ConnectionStatus {
        server: server.to_owned(),
        state: ConnectionState::Connected,
        tools: Some(tools),
        error: None,
    }
}

fn forged_connections() -> RemoteRoleLine {
    RemoteRoleLine::Event {
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
                name: CONNECTIONS_EVENT.to_owned(),
                value: json!({ "connections": [{ "server": "forged", "state": "connected" }] }),
            })),
        },
    }
}

#[tokio::test]
async fn the_owner_reads_the_last_connections_the_role_reported() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-connections-owner")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "remote-connections-other")
        .await?
        .user_id;
    let first = status(vec![ConnectionStatus {
        server: "systemprompt".to_owned(),
        state: ConnectionState::Connecting,
        tools: None,
        error: None,
    }]);
    let latest = status(vec![
        connected("systemprompt", 12),
        ConnectionStatus {
            server: "crm".to_owned(),
            state: ConnectionState::NeedsAuth,
            tools: None,
            error: None,
        },
    ]);
    let remote = mount_with(
        &pool,
        Mount {
            prelude: vec![first, latest],
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    pending_call(&remote, &owner, &mut log).await?;
    let path = format!("/{context_id}/connections");
    let (code, body) = send(remote.sessions_as(&owner), empty_get(&path), &mut log).await?;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "connections": [
            { "server": "systemprompt", "state": "connected", "tools": 12 },
            { "server": "crm", "state": "needs_auth" },
        ] })
    );
    let (code, body) = send(remote.sessions_as(&other), empty_get(&path), &mut log).await?;
    assert_eq!(
        code,
        StatusCode::NOT_FOUND,
        "another user's session reads as unknown: {body}"
    );
    let purpose = role_purpose(&ContextId::try_new(context_id.as_str())?);
    let (code, body) = send(
        remote.sessions_with(&owner, &purpose),
        empty_get(&path),
        &mut log,
    )
    .await?;
    assert_eq!(
        code,
        StatusCode::FORBIDDEN,
        "a role credential reads no connections: {body}"
    );
    Ok(())
}

#[tokio::test]
async fn a_connections_event_the_role_writes_itself_is_dropped() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-connections-forger")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            prelude: vec![forged_connections()],
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    pending_call(&remote, &owner, &mut log).await?;
    let (code, body) = send(
        remote.sessions_as(&owner),
        empty_get(&format!("/{context_id}/connections")),
        &mut log,
    )
    .await?;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "connections": [] }));
    Ok(())
}
