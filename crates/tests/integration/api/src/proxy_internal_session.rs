//! Managed-MCP proxy edge: every request is authenticated on its own
//! credential, a session id is bound to its server and principal, the proxy
//! owns the identity headers the backend sees, the request body is capped, and
//! a named context id is honoured only for the caller who owns it. A remote
//! role's request is held to the same edge and names only its own session's
//! context; a `tools/call` frame it sends that the proxy cannot govern, or
//! one to a `prompt` tool naming no allowed held call, is answered as a
//! JSON-RPC error without reaching the backend. Its owner's own `tools/call`
//! is governed by the chain alone: a frame naming no valid tool is refused,
//! and a call to a `prompt` tool the chain allows is forwarded.

use axum::body::Body;
use axum::http::Request;
use systemprompt_agent::repository::ContextRepository;
use systemprompt_identifiers::{
    Actor, AgentName, ContextId, JwtToken, McpServerId, SessionId, TraceId, UserId,
};
use systemprompt_mcp::repository::McpProxySessionRepository;
use systemprompt_models::RequestContext;
use systemprompt_models::api::contexts::ContextKind;
use systemprompt_models::auth::UserType;
use systemprompt_models::sessions::role_purpose;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, TestBootstrap, init_services_bootstrap, mint_admin_jwt,
    seed_running_service, seed_user_row, test_app_context_on, test_config, test_db_pool,
};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::common::body_to_string;

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
const LIST: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;

struct Edge {
    name: String,
    backend: MockServer,
    ctx: std::sync::Arc<systemprompt_runtime::AppContext>,
    pool: systemprompt_database::DbPool,
    _boot: TestBootstrap,
}

struct Caller {
    user: UserId,
    token: String,
}

async fn caller(pool: &systemprompt_database::DbPool) -> Caller {
    let user = UserId::new(Uuid::new_v4().to_string());
    seed_user_row(
        pool,
        &user,
        &format!("{}@proxy-edge.invalid", user.as_str()),
    )
    .await
    .expect("seed caller");
    let token = mint_admin_jwt(&user, "proxy-edge@test.invalid", &test_config().jwt_issuer)
        .as_str()
        .to_owned();
    Caller { user, token }
}

async fn edge(issued_session: &str) -> anyhow::Result<Edge> {
    edge_with_policy(issued_session, "allow").await
}

async fn edge_with_policy(issued_session: &str, tool_policy: &str) -> anyhow::Result<Edge> {
    let listener = (5000..=5999)
        .find_map(|port| std::net::TcpListener::bind(("127.0.0.1", port)).ok())
        .expect("an allowed MCP port is available");
    let backend = MockServer::builder().listener(listener).start().await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/json")
                .insert_header("mcp-session-id", issued_session)
                .set_body_json(serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": {}})),
        )
        .mount(&backend)
        .await;
    let name = format!("edge_mcp_{}", Uuid::new_v4().simple());
    let services = format!(
        r#"mcp_servers:
  {name}:
    server_type: internal
    binary: fixture
    package: fixture
    port: {}
    enabled: true
    tool_policy: {tool_policy}
    display_in_web: false
    oauth:
      required: true
      scopes: [admin]
      audience: mcp
      client_id: null
settings:
  agent_port_range: [4000, 4999]
  mcp_port_range: [5000, 5999]
"#,
        backend.address().port()
    );
    let boot = init_services_bootstrap(&services);
    let manifest_dir = boot.system_path.join("extensions").join("fixture");
    std::fs::create_dir_all(&manifest_dir)?;
    std::fs::write(
        manifest_dir.join("manifest.yaml"),
        "extension:\n  type: mcp\n  name: fixture\n  binary: fixture\n",
    )?;
    let pool = test_db_pool().await;
    let ctx = test_app_context_on(&boot).await;
    seed_running_service(&ctx, &name, "mcp", backend.address().port()).await?;
    Ok(Edge {
        name,
        backend,
        ctx,
        pool,
        _boot: boot,
    })
}

fn request(
    edge: &Edge,
    who: Option<&Caller>,
    session: Option<&str>,
    body: Body,
) -> anyhow::Result<Request<Body>> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(format!("/{}/mcp", edge.name))
        .header("content-type", "application/json")
        .header("x-systemprompt-mcp-hop", "forged")
        .header("x-proxy-verified", "true")
        .header("x-user-permissions", "admin")
        .header("x-user-roles", "admin")
        .header("x-user-id", "forged-user");
    if let Some(caller) = who {
        builder = builder.header("authorization", format!("Bearer {}", caller.token));
    }
    if let Some(session) = session {
        builder = builder.header("mcp-session-id", session);
    }
    let mut request = builder.body(body)?;
    let actor_user = who.map_or_else(UserId::generate, |caller| caller.user.clone());
    let mut rc = RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::system(),
        Actor::user(actor_user),
    );
    if let Some(caller) = who {
        rc = rc
            .with_auth_token(JwtToken::new(caller.token.clone()))
            .with_user_type(UserType::User);
    }
    request.extensions_mut().insert(rc);
    Ok(request)
}

async fn send(edge: &Edge, request: Request<Body>) -> anyhow::Result<(http::StatusCode, String)> {
    let response =
        super::common::with_config(super::common::mcp_proxy_router(&edge.ctx), &edge.ctx)
            .oneshot(request)
            .await?;
    body_to_string(response).await
}

async fn upstream_count(edge: &Edge) -> usize {
    edge.backend
        .received_requests()
        .await
        .expect("wiremock request recording")
        .len()
}

fn issued() -> String {
    format!("edge-{}", Uuid::new_v4().simple())
}

#[tokio::test]
async fn a_request_carrying_only_a_session_id_is_challenged() -> anyhow::Result<()> {
    let session = issued();
    let edge = edge(&session).await?;
    McpProxySessionRepository::new(&edge.pool)
        .bind(
            &SessionId::new(session.as_str()),
            &McpServerId::new(edge.name.as_str()),
            Some(&caller(&edge.pool).await.user),
        )
        .await?;

    let (status, body) = send(
        &edge,
        request(&edge, None, Some(&session), Body::from(LIST))?,
    )
    .await?;

    assert_eq!(status, http::StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn an_authenticated_session_flow_reaches_the_backend_with_proxy_owned_identity()
-> anyhow::Result<()> {
    let session = issued();
    let edge = edge(&session).await?;
    let alice = caller(&edge.pool).await;

    let (status, body) = send(&edge, request(&edge, Some(&alice), None, Body::from(INIT))?).await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");
    let (status, body) = send(
        &edge,
        request(&edge, Some(&alice), Some(&session), Body::from(LIST))?,
    )
    .await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");

    let received = edge.backend.received_requests().await.expect("recording");
    assert_eq!(received.len(), 2);
    let server = McpServerId::new(edge.name.as_str());
    let tokens = edge.ctx.token_authority();
    let mut hop_sessions = Vec::new();
    for upstream in &received {
        let header = |name: &str| upstream.headers.get(name).and_then(|v| v.to_str().ok());
        assert_eq!(header("x-proxy-verified"), None);
        assert_eq!(header("x-user-permissions"), None);
        assert_eq!(header("x-user-roles"), None);
        assert_eq!(header("x-user-id"), None);
        assert_eq!(
            header("authorization"),
            Some(format!("Bearer {}", alice.token).as_str())
        );
        let hop =
            header("x-systemprompt-mcp-hop").expect("every forwarded request carries a hop token");
        let claims = tokens
            .verify_mcp_hop(hop, &server)
            .expect("the hop token verifies for this server");
        assert_eq!(claims.identity.user_id, alice.user);
        assert_eq!(
            claims.identity.user.as_ref().map(|user| user.id.clone()),
            Some(alice.user.clone())
        );
        hop_sessions.push(claims.identity.mcp_session);
    }
    assert_eq!(hop_sessions, vec![None, Some(session.clone())]);
    assert_eq!(
        received[1]
            .headers
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok()),
        Some(session.as_str())
    );
    Ok(())
}

#[tokio::test]
async fn another_principal_presenting_a_bound_session_gets_not_found() -> anyhow::Result<()> {
    let session = issued();
    let edge = edge(&session).await?;
    let alice = caller(&edge.pool).await;
    let bob = caller(&edge.pool).await;
    let (status, _) = send(&edge, request(&edge, Some(&alice), None, Body::from(INIT))?).await?;
    assert_eq!(status, http::StatusCode::OK);

    let (status, body) = send(
        &edge,
        request(&edge, Some(&bob), Some(&session), Body::from(LIST))?,
    )
    .await?;

    assert_eq!(status, http::StatusCode::NOT_FOUND, "{body}");
    assert!(body.contains("session_not_found"), "{body}");
    assert_eq!(upstream_count(&edge).await, 1);
    Ok(())
}

#[tokio::test]
async fn a_session_bound_to_another_server_gets_not_found() -> anyhow::Result<()> {
    let session = issued();
    let edge = edge(&session).await?;
    let alice = caller(&edge.pool).await;
    McpProxySessionRepository::new(&edge.pool)
        .bind(
            &SessionId::new(session.as_str()),
            &McpServerId::new(format!("other_{}", Uuid::new_v4().simple())),
            Some(&alice.user),
        )
        .await?;

    let (status, body) = send(
        &edge,
        request(&edge, Some(&alice), Some(&session), Body::from(LIST))?,
    )
    .await?;

    assert_eq!(status, http::StatusCode::NOT_FOUND, "{body}");
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn a_declared_oversize_body_is_refused_before_it_is_read() -> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;
    let mut oversize = request(&edge, Some(&alice), None, Body::empty())?;
    oversize
        .headers_mut()
        .insert("content-length", http::HeaderValue::from_static("8388608"));

    let (status, body) = send(&edge, oversize).await?;

    assert_eq!(status, http::StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn a_streamed_body_past_the_cap_is_refused() -> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;
    let chunks =
        (0..9).map(|_| Ok::<_, std::io::Error>(bytes::Bytes::from(vec![b' '; 512 * 1024])));
    let body = Body::from_stream(futures::stream::iter(chunks));

    let (status, body) = send(&edge, request(&edge, Some(&alice), None, body)?).await?;

    assert_eq!(status, http::StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    Ok(())
}

async fn context_of(edge: &Edge, owner: &UserId) -> anyhow::Result<ContextId> {
    Ok(ContextRepository::new(&edge.pool)
        .create_context(owner, None, "proxy-edge", ContextKind::User)
        .await?)
}

fn naming_context(edge: &Edge, who: &Caller, context: &str) -> anyhow::Result<Request<Body>> {
    let mut request = request(edge, Some(who), None, Body::from(INIT))?;
    request
        .headers_mut()
        .insert("x-context-id", http::HeaderValue::from_str(context)?);
    Ok(request)
}

#[tokio::test]
async fn a_context_id_the_caller_does_not_own_is_refused_before_the_backend() -> anyhow::Result<()>
{
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;
    let bob = caller(&edge.pool).await;
    let foreign = context_of(&edge, &bob.user).await?;

    let (status, body) = send(&edge, naming_context(&edge, &alice, foreign.as_str())?).await?;

    assert_eq!(status, http::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("context_not_owned"), "{body}");
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn a_context_id_nobody_owns_is_refused_before_the_backend() -> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;

    let (status, body) = send(
        &edge,
        naming_context(&edge, &alice, ContextId::generate().as_str())?,
    )
    .await?;

    assert_eq!(status, http::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("context_not_owned"), "{body}");
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn a_context_id_the_caller_owns_reaches_the_backend() -> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;
    let owned = context_of(&edge, &alice.user).await?;

    let (status, body) = send(&edge, naming_context(&edge, &alice, owned.as_str())?).await?;

    assert_eq!(status, http::StatusCode::OK, "{body}");
    assert_eq!(upstream_count(&edge).await, 1);
    Ok(())
}

fn as_role(request: Request<Body>) -> Request<Body> {
    as_role_of(request, &ContextId::generate())
}

fn as_role_of(mut request: Request<Body>, session: &ContextId) -> Request<Body> {
    if let Some(context) = request.extensions_mut().remove::<RequestContext>() {
        request
            .extensions_mut()
            .insert(context.with_caller_purpose(role_purpose(session)));
    }
    request
}

const NAMELESS_CALL: &str = r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{}}"#;
const BATCHED_CALL: &str =
    r#"[{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"anything"}}]"#;

#[tokio::test]
async fn a_role_naming_a_context_its_owner_does_not_own_is_refused_before_the_backend()
-> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;
    let bob = caller(&edge.pool).await;
    let foreign = context_of(&edge, &bob.user).await?;

    let (status, body) = send(
        &edge,
        as_role(naming_context(&edge, &alice, foreign.as_str())?),
    )
    .await?;

    assert_eq!(status, http::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("context_not_owned"), "{body}");
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn a_role_names_only_its_own_sessions_context() -> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;
    let its_session = context_of(&edge, &alice.user).await?;
    let another_session = context_of(&edge, &alice.user).await?;

    let (status, body) = send(
        &edge,
        as_role_of(
            naming_context(&edge, &alice, another_session.as_str())?,
            &its_session,
        ),
    )
    .await?;
    assert_eq!(status, http::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("context_not_owned"), "{body}");
    assert_eq!(upstream_count(&edge).await, 0);

    let (status, body) = send(
        &edge,
        as_role_of(
            naming_context(&edge, &alice, its_session.as_str())?,
            &its_session,
        ),
    )
    .await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");
    assert_eq!(upstream_count(&edge).await, 1);
    Ok(())
}

const PROMPTED_CALL: &str = r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"send_message","arguments":{"to":"a"}}}"#;

#[tokio::test]
async fn a_role_call_to_a_prompt_tool_naming_no_allowed_held_call_is_refused() -> anyhow::Result<()>
{
    let edge = edge_with_policy(&issued(), "prompt").await?;
    let alice = caller(&edge.pool).await;
    let ledger = super::role_held_calls::mount(
        &edge.pool,
        std::sync::Arc::clone(&edge.ctx),
        super::routes_sessions::permitting()?,
    );
    let its_session = super::role_held_calls::session(&ledger, &alice.user).await?;

    let (status, body) = send(
        &edge,
        as_role_of(
            request(&edge, Some(&alice), None, Body::from(PROMPTED_CALL))?,
            &its_session,
        ),
    )
    .await?;

    assert_eq!(status, http::StatusCode::OK, "{body}");
    let answer: serde_json::Value = serde_json::from_str(&body)?;
    assert_eq!(
        answer["error"]["data"]["reason"], "approval_required",
        "{body}"
    );
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn a_role_frame_that_is_not_a_tool_call_reaches_the_backend() -> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;

    let (status, body) = send(
        &edge,
        as_role(request(&edge, Some(&alice), None, Body::from(INIT))?),
    )
    .await?;

    assert_eq!(status, http::StatusCode::OK, "{body}");
    assert_eq!(upstream_count(&edge).await, 1);
    Ok(())
}

#[tokio::test]
async fn a_role_tool_call_the_proxy_cannot_govern_is_answered_without_the_backend()
-> anyhow::Result<()> {
    let edge = edge(&issued()).await?;
    let alice = caller(&edge.pool).await;

    for (frame, reason) in [
        (NAMELESS_CALL, "invalid_tool_name"),
        (BATCHED_CALL, "frame_not_allowed"),
    ] {
        let (status, body) = send(
            &edge,
            as_role(request(&edge, Some(&alice), None, Body::from(frame))?),
        )
        .await?;
        assert_eq!(status, http::StatusCode::OK, "{body}");
        let answer: serde_json::Value = serde_json::from_str(&body)?;
        assert_eq!(answer["error"]["data"]["reason"], reason, "{body}");
    }
    assert_eq!(upstream_count(&edge).await, 0);
    Ok(())
}

#[tokio::test]
async fn the_owners_own_tool_call_is_governed_but_not_held_by_the_role_check() -> anyhow::Result<()>
{
    let edge = edge_with_policy(&issued(), "prompt").await?;
    let alice = caller(&edge.pool).await;

    let (status, body) = send(
        &edge,
        request(&edge, Some(&alice), None, Body::from(NAMELESS_CALL))?,
    )
    .await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");
    let answer: serde_json::Value = serde_json::from_str(&body)?;
    assert_eq!(
        answer["error"]["data"]["reason"], "invalid_tool_name",
        "{body}"
    );
    assert_eq!(upstream_count(&edge).await, 0);

    let (status, body) = send(
        &edge,
        request(&edge, Some(&alice), None, Body::from(PROMPTED_CALL))?,
    )
    .await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");
    assert_eq!(upstream_count(&edge).await, 1);
    Ok(())
}
