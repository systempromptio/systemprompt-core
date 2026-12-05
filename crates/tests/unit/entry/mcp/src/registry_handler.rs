//! `handle_mcp_registry` projects the registry the `mcp` member provides into
//! the discovery document clients read. A success carries every listed server
//! under `data` with its endpoint synthesised from the server name; a
//! registry that cannot be read is the typed 5xx envelope with the fixed
//! public message, never an empty server list. An anonymous caller reads each
//! server's name, description and endpoint and nothing else.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Extension;
use axum::extract::State;
use axum::http::StatusCode;
use systemprompt_identifiers::{AgentName, ContextId, SessionId, TraceId, UserId};
use systemprompt_mcp_entry::http::{McpRegistryState, handle_mcp_registry};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_traits::{McpRegistryProvider, McpServerInfo, RegistryError, ServiceOAuthConfig};

enum Stub {
    Servers(Vec<McpServerInfo>),
    Unreadable,
}

#[async_trait]
impl McpRegistryProvider for Stub {
    async fn get_server(&self, name: &str) -> Result<McpServerInfo, RegistryError> {
        Err(RegistryError::NotFound {
            service: systemprompt_identifiers::ServiceName::new(name),
        })
    }

    async fn list_enabled_servers(&self) -> Result<Vec<McpServerInfo>, RegistryError> {
        match self {
            Self::Servers(servers) => Ok(servers.clone()),
            Self::Unreadable => Err(RegistryError::Configuration(
                "services config unreadable".into(),
            )),
        }
    }

    async fn managed_servers(&self) -> Result<Vec<McpServerInfo>, RegistryError> {
        self.list_enabled_servers().await
    }

    async fn validate(&self) -> Result<(), RegistryError> {
        self.list_enabled_servers().await.map(|_| ())
    }
}

fn server(name: &str) -> McpServerInfo {
    McpServerInfo {
        name: name.to_owned(),
        version: "2.1.0".to_owned(),
        description: "An enabled fixture MCP server".to_owned(),
        port: None,
        display_in_web: true,
        enabled: true,
        oauth: ServiceOAuthConfig {
            required: true,
            scopes: vec!["user".to_owned(), "mcp".to_owned()],
            audience: "mcp".to_owned(),
            ema: false,
        },
    }
}

fn caller(user_type: UserType) -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("test-agent").expect("valid AgentName"),
        systemprompt_identifiers::Actor::user(UserId::new("registry_reader")),
    )
    .with_user_type(user_type)
}

async fn call_as(stub: Stub, user_type: UserType) -> (StatusCode, serde_json::Value) {
    let response = handle_mcp_registry(
        Extension(caller(user_type)),
        State(McpRegistryState::new(Arc::new(stub))),
    )
    .await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("body");
    (status, serde_json::from_slice(&bytes).expect("a JSON body"))
}

#[tokio::test]
async fn a_listed_server_carries_its_fields_and_a_synthesised_endpoint() {
    let (status, body) = call_as(
        Stub::Servers(vec![server("fixture_enabled_mcp")]),
        UserType::User,
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let entries = body["data"].as_array().expect("servers under data");
    assert_eq!(entries.len(), 1, "{body}");
    let entry = &entries[0];
    assert_eq!(entry["name"], "fixture_enabled_mcp");
    assert_eq!(entry["version"], "2.1.0");
    assert_eq!(entry["description"], "An enabled fixture MCP server");
    assert_eq!(entry["display_in_web"], true);
    assert_eq!(entry["oauth_required"], true);
    assert_eq!(entry["oauth_scopes"], serde_json::json!(["user", "mcp"]));
    assert_eq!(entry["status"], "enabled");
    assert!(
        entry.get("port").is_none(),
        "no port is listed for an external server: {entry}"
    );
    assert_eq!(
        entry["endpoint"],
        systemprompt_models::modules::ApiPaths::mcp_server_endpoint("fixture_enabled_mcp")
    );
    assert!(body["meta"]["version"].is_string(), "{body}");
}

#[tokio::test]
async fn an_empty_registry_is_an_empty_list() {
    let (status, body) = call_as(Stub::Servers(Vec::new()), UserType::User).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"], serde_json::json!([]), "{body}");
}

#[tokio::test]
async fn an_unreadable_registry_is_the_fixed_server_error_and_never_an_empty_list() {
    let (status, body) = call_as(Stub::Unreadable, UserType::User).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(body["code"], "internal_error", "{body}");
    assert_eq!(body["message"], "Internal server error", "{body}");
    assert!(
        !body.to_string().contains("services config unreadable"),
        "the cause stays in the log: {body}"
    );
    assert!(!body["data"].is_array(), "{body}");
}

fn exposed(name: &str) -> McpServerInfo {
    McpServerInfo {
        port: Some(5012),
        ..server(name)
    }
}

fn disabled(name: &str) -> McpServerInfo {
    McpServerInfo {
        enabled: false,
        ..server(name)
    }
}

#[tokio::test]
async fn an_anonymous_caller_reads_only_name_description_and_endpoint() {
    let stub = Stub::Servers(vec![
        exposed("fixture_local_mcp"),
        disabled("fixture_off_mcp"),
    ]);
    let (status, body) = call_as(stub, UserType::Anon).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let entries = body["data"].as_array().expect("servers under data");
    assert_eq!(entries.len(), 1, "a disabled server is not listed: {body}");
    let entry = entries[0].as_object().expect("an entry object");
    let mut keys: Vec<&str> = entry.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["description", "endpoint", "name"], "{body}");
    assert_eq!(entry["name"], "fixture_local_mcp");
    assert_eq!(
        entry["endpoint"],
        systemprompt_models::modules::ApiPaths::mcp_server_endpoint("fixture_local_mcp")
    );
}

#[tokio::test]
async fn an_authenticated_caller_still_reads_the_full_entry() {
    let (status, body) = call_as(
        Stub::Servers(vec![exposed("fixture_local_mcp")]),
        UserType::User,
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let entry = &body["data"][0];
    assert_eq!(entry["port"], 5012, "{body}");
    assert_eq!(entry["version"], "2.1.0");
    assert_eq!(entry["oauth_scopes"], serde_json::json!(["user", "mcp"]));
}
