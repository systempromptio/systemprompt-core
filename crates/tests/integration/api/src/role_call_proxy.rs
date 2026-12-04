//! A remote role's `tools/call` at the MCP proxy, end to end against a
//! managed server: a spent allow reaches the server exactly once and as the
//! frame the proxy judged; a body with a duplicate key or an inexact number
//! (including keys equal only after unescaping) never reaches it; an allow
//! held for one server is refused on another,
//! however the two names fold; a held call's own pending decision beats the
//! session's standing grant; a governance deny beats a standing grant; a
//! composition without the conferred ledger refuses; and every admission and
//! refusal is recorded with the role's purpose and what settled it.

use anyhow::Result;
use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use systemprompt_identifiers::{
    Actor, AgentName, CallId, ContextId, ExtensionId, JwtToken, SessionId, TraceId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::{ApprovalDecision, HELD_CALL_META_KEY, role_purpose};
use systemprompt_test_fixtures::{
    DisposableDb, TestBootstrap, fixture_admitted, fixture_admitted_without,
    fixture_app_context_reloaded_on, init_services_bootstrap, mint_admin_jwt, seed_running_service,
    seed_user_row, test_app_context_on_with, test_config, test_db_pool,
};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::common::body_to_string;
use super::role_held_calls::{Ledger, decide, hold, mount, session, target};

pub(super) struct Server {
    pub(super) name: String,
    pub(super) backend: MockServer,
}

pub(super) struct Edge {
    pub(super) servers: Vec<Server>,
    pub(super) ctx: std::sync::Arc<systemprompt_runtime::AppContext>,
    pub(super) pool: systemprompt_database::DbPool,
    pub(super) ledger: Ledger,
    _boot: TestBootstrap,
    _database: Option<DisposableDb>,
}

pub(super) enum Composition {
    Fixture,
    WithoutLedger,
    ForgedLedger,
    OwnDatabase,
}

async fn backend() -> MockServer {
    let listener = (5000..=5999)
        .find_map(|port| std::net::TcpListener::bind(("127.0.0.1", port)).ok())
        .expect("an allowed MCP port is available");
    let backend = MockServer::builder().listener(listener).start().await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/json")
                .set_body_json(json!({"jsonrpc": "2.0", "id": 1, "result": {}})),
        )
        .mount(&backend)
        .await;
    backend
}

pub(super) const DISABLED: &str = "disabled";

fn services_yaml(servers: &[Server]) -> String {
    let mut yaml = String::from("mcp_servers:\n");
    for server in servers {
        yaml.push_str(&format!(
            "  {}:\n    server_type: internal\n    binary: fixture\n    package: fixture\n    port: {}\n    enabled: {}\n    tool_policy: prompt\n    display_in_web: false\n    oauth:\n      required: true\n      scopes: [admin]\n      audience: mcp\n      client_id: null\n",
            server.name,
            server.backend.address().port(),
            !server.name.ends_with(DISABLED)
        ));
    }
    yaml.push_str("settings:\n  agent_port_range: [4000, 4999]\n  mcp_port_range: [5000, 5999]\n");
    yaml
}

pub(super) async fn edge(names: &[&str], composition: Composition) -> Result<Edge> {
    let prefix = format!("role_{}", Uuid::new_v4().simple());
    let mut servers = Vec::new();
    for name in names {
        servers.push(Server {
            name: format!("{prefix}{name}"),
            backend: backend().await,
        });
    }
    let boot = init_services_bootstrap(&services_yaml(&servers));
    let manifest_dir = boot.system_path.join("extensions").join("fixture");
    std::fs::create_dir_all(&manifest_dir)?;
    std::fs::write(
        manifest_dir.join("manifest.yaml"),
        "extension:\n  type: mcp\n  name: fixture\n  binary: fixture\n",
    )?;
    let (ctx, pool, database) = match composition {
        Composition::Fixture => (
            test_app_context_on_with(&boot, fixture_admitted()).await,
            test_db_pool().await,
            None,
        ),
        Composition::WithoutLedger => (
            test_app_context_on_with(
                &boot,
                fixture_admitted_without(&[ExtensionId::new("agent_runs")]),
            )
            .await,
            test_db_pool().await,
            None,
        ),
        Composition::ForgedLedger => (
            test_app_context_on_with(
                &boot,
                super::role_call_forged::admitted_with_forged_ledger(),
            )
            .await,
            test_db_pool().await,
            None,
        ),
        Composition::OwnDatabase => {
            let database = DisposableDb::with_schema("rolecall").await;
            let ctx =
                fixture_app_context_reloaded_on(&boot, database.url(), fixture_admitted()).await?;
            (ctx, database.test_pool().await, Some(database))
        },
    };
    for server in &servers {
        seed_running_service(&ctx, &server.name, "mcp", server.backend.address().port()).await?;
    }
    let ledger = mount(
        &pool,
        std::sync::Arc::clone(&ctx),
        super::routes_sessions::permitting()?,
    );
    Ok(Edge {
        servers,
        ctx,
        pool,
        ledger,
        _boot: boot,
        _database: database,
    })
}

pub(super) async fn alice(edge: &Edge) -> Result<(UserId, String)> {
    let user = UserId::new(Uuid::new_v4().to_string());
    seed_user_row(
        &edge.pool,
        &user,
        &format!("{}@role-call.invalid", user.as_str()),
    )
    .await?;
    let token = mint_admin_jwt(&user, "role-call@test.invalid", &test_config().jwt_issuer)
        .as_str()
        .to_owned();
    Ok((user, token))
}

pub(super) fn call(id: u64, tool: &str, arguments: &Value, held: Option<&CallId>) -> String {
    let mut params = json!({ "name": tool, "arguments": arguments });
    if let Some(held) = held {
        params["_meta"] = json!({ HELD_CALL_META_KEY: held.as_str() });
    }
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }).to_string()
}

pub(super) async fn send(
    edge: &Edge,
    server: &str,
    who: &(UserId, String),
    session: &ContextId,
    body: String,
) -> Result<Value> {
    send_in(edge, server, who, (session, &SessionId::generate()), body).await
}

pub(super) async fn send_in(
    edge: &Edge,
    server: &str,
    who: &(UserId, String),
    sessions: (&ContextId, &SessionId),
    body: String,
) -> Result<Value> {
    let (status, body) = post(edge, server, who, sessions, body).await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");
    Ok(serde_json::from_str(&body)?)
}

pub(super) async fn post(
    edge: &Edge,
    server: &str,
    who: &(UserId, String),
    (session, token_session): (&ContextId, &SessionId),
    body: String,
) -> Result<(http::StatusCode, String)> {
    let mut request = Request::builder()
        .method("POST")
        .uri(format!("/{server}/mcp"))
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {}", who.1))
        .body(Body::from(body))?;
    let context = RequestContext::new(
        token_session.clone(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::system(),
        Actor::user(who.0.clone()),
    )
    .with_auth_token(JwtToken::new(who.1.clone()))
    .with_caller_purpose(role_purpose(session));
    request.extensions_mut().insert(context);
    let response =
        super::common::with_config(super::common::mcp_proxy_router(&edge.ctx), &edge.ctx)
            .oneshot(request)
            .await?;
    Ok(body_to_string(response).await?)
}

pub(super) fn reason(answer: &Value) -> &str {
    answer["error"]["data"]["reason"]
        .as_str()
        .unwrap_or_default()
}

pub(super) async fn received(server: &Server) -> Vec<Value> {
    server
        .backend
        .received_requests()
        .await
        .expect("wiremock request recording")
        .iter()
        .map(|request| serde_json::from_slice(&request.body).expect("a JSON frame"))
        .collect()
}

pub(super) async fn records(
    edge: &Edge,
    user: &UserId,
) -> Result<Vec<(String, String, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT decision, policy, reason, evaluated_rules::text FROM governance_decisions \
         WHERE user_id = $1 ORDER BY created_at",
    )
    .bind(user.as_str())
    .fetch_all(edge.pool.pool().as_ref())
    .await?)
}

pub(super) fn arguments() -> Value {
    super::role_held_calls::arguments()
}

#[tokio::test]
async fn a_spent_allow_reaches_the_server_exactly_once_as_the_judged_frame() -> Result<()> {
    let edge = edge(&["cal"], Composition::Fixture).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let held = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&server.name, "create_event")),
    )
    .await?;
    decide(&edge.ledger, &who.0, &held, ApprovalDecision::Allow).await?;

    let frame = call(1, "create_event", &arguments(), Some(&held));
    let answer = send(&edge, &server.name, &who, &context, frame.clone()).await?;
    assert!(answer.get("error").is_none(), "{answer}");
    let seen = received(server).await;
    assert_eq!(seen, vec![serde_json::from_str::<Value>(&frame)?]);

    let replay = send(&edge, &server.name, &who, &context, frame).await?;
    assert_eq!(reason(&replay), "approval_spent");
    assert_eq!(received(server).await.len(), 1, "a replay never reaches it");

    let recorded = records(&edge, &who.0).await?;
    let purpose = role_purpose(&context);
    assert!(
        recorded
            .iter()
            .any(|(decision, policy, _, rules)| decision == "allow"
                && policy == "held_call_approval"
                && rules.contains(held.as_str())
                && rules.contains(&purpose)),
        "the admission names the held call and the role: {recorded:?}"
    );
    assert!(
        recorded
            .iter()
            .any(|(decision, policy, why, rules)| decision == "deny"
                && policy == "held_call_approval"
                && why == "approval_spent"
                && rules.contains(&purpose)),
        "the replay's refusal is recorded: {recorded:?}"
    );
    assert!(
        recorded
            .iter()
            .all(|(_, _, _, rules)| !rules.contains("standup")),
        "no record carries the call's arguments"
    );
    Ok(())
}

#[tokio::test]
async fn a_body_the_server_could_read_differently_never_reaches_it() -> Result<()> {
    let edge = edge(&["dup"], Composition::Fixture).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    for body in [
        r#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"tools/call","params":{"name":"x"}}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","arguments":{"path":"/etc/passwd","path":"/tmp/x"}}}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","arguments":{"n":18446744073709551617}}}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","arguments":{"a":1,"\u0061":2}}}"#,
    ] {
        let answer = send(&edge, &server.name, &who, &context, body.to_owned()).await?;
        assert_eq!(reason(&answer), "unreadable_frame", "{body}");
    }
    assert!(received(server).await.is_empty());
    let recorded = records(&edge, &who.0).await?;
    assert_eq!(
        recorded
            .iter()
            .filter(
                |(decision, policy, ..)| decision == "deny" && (policy == "role_frame_validation")
            )
            .count(),
        4,
        "{recorded:?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_allow_held_for_one_server_is_refused_on_another() -> Result<()> {
    let edge = edge(&["a", "a_b"], Composition::Fixture).await?;
    let (a, a_b) = (&edge.servers[0], &edge.servers[1]);
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let held = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&a.name, "b_c")),
    )
    .await?;
    decide(&edge.ledger, &who.0, &held, ApprovalDecision::Allow).await?;

    let elsewhere = send(
        &edge,
        &a_b.name,
        &who,
        &context,
        call(1, "c", &arguments(), Some(&held)),
    )
    .await?;
    assert_eq!(reason(&elsewhere), "approval_other_tool");
    assert!(received(a_b).await.is_empty());

    let own = send(
        &edge,
        &a.name,
        &who,
        &context,
        call(2, "b_c", &arguments(), Some(&held)),
    )
    .await?;
    assert!(own.get("error").is_none(), "{own}");
    assert_eq!(received(a).await.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_held_calls_own_pending_decision_beats_the_sessions_grant() -> Result<()> {
    let edge = edge(&["grant"], Composition::Fixture).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let aim = target(&server.name, "create_event");
    let granted = hold(&edge.ledger, &who.0, &context, Some(&aim)).await?;
    decide(
        &edge.ledger,
        &who.0,
        &granted,
        ApprovalDecision::AllowForSession,
    )
    .await?;
    let pending = hold(&edge.ledger, &who.0, &context, Some(&aim)).await?;

    let named = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "create_event", &arguments(), Some(&pending)),
    )
    .await?;
    assert_eq!(reason(&named), "approval_not_allowed");
    assert!(received(server).await.is_empty());

    let unnamed = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(2, "create_event", &arguments(), None),
    )
    .await?;
    assert!(unnamed.get("error").is_none(), "{unnamed}");
    assert_eq!(received(server).await.len(), 1);
    let recorded = records(&edge, &who.0).await?;
    assert!(
        recorded
            .iter()
            .any(|(decision, _, _, rules)| decision == "allow" && rules.contains("standing grant")),
        "the grant's admission is recorded: {recorded:?}"
    );
    Ok(())
}

pub(super) const ENFORCED_SECRET_SCAN: &str = "governance:
  mode: enforce
  policies:
    - id: secret_scan
      patterns:
        - id: cloud-access-key
          name: Cloud Access Key
          regex: 'AKIA[0-9A-Z]{16}'
          redact_whole_value: true
";

#[tokio::test]
async fn a_governance_deny_beats_a_standing_grant() -> Result<()> {
    let edge = edge(&["gov"], Composition::OwnDatabase).await?;
    systemprompt_test_fixtures::apply_governance(&edge.ctx, ENFORCED_SECRET_SCAN).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let granted = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&server.name, "upload")),
    )
    .await?;
    decide(
        &edge.ledger,
        &who.0,
        &granted,
        ApprovalDecision::AllowForSession,
    )
    .await?;

    let secret = json!({ "key": "AKIAIOSFODNN7EXAMPLE" });
    let denied = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "upload", &secret, None),
    )
    .await?;
    assert_eq!(reason(&denied), "policy_denied");
    assert!(received(server).await.is_empty());

    let clean = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(2, "upload", &arguments(), None),
    )
    .await?;
    assert!(clean.get("error").is_none(), "{clean}");
    assert_eq!(received(server).await.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_composition_without_the_conferred_ledger_refuses_a_call_needing_approval() -> Result<()>
{
    let edge = edge(&["bare"], Composition::WithoutLedger).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = ContextId::generate();
    let answer = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "create_event", &arguments(), None),
    )
    .await?;
    assert_eq!(reason(&answer), "approval_unavailable");
    assert!(received(server).await.is_empty());
    let recorded = records(&edge, &who.0).await?;
    assert!(
        recorded
            .iter()
            .any(|(decision, policy, why, _)| decision == "deny"
                && policy == "held_call_approval"
                && why == "approval_unavailable"),
        "{recorded:?}"
    );
    Ok(())
}
