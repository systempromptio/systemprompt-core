//! The proxy governs every caller's `tools/call` to a managed server, not
//! only a remote role's: a direct caller's call under a deny rule is refused
//! before the server; an A2A agent's call the chain holds is answered pending
//! with its held call's id and never reaches the server, a retry with the
//! same arguments rejoins that held call, the owner's allow admits exactly
//! one call, and the next call is held anew; another user's decision admits
//! nothing; a frame that is not a `tools/call` passes; a batch carrying a
//! `tools/call` is refused; and an anonymous caller's `tools/call` is refused
//! `caller_unidentified` before the server, holding nothing, while its other
//! frames pass.

use anyhow::Result;
use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use systemprompt_identifiers::{
    Actor, AgentName, CallId, ContextId, JwtToken, SessionId, TraceId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_models::sessions::ApprovalDecision;
use tower::ServiceExt;

use super::common::body_to_string;
use super::role_call_proxy::{Composition, Edge, alice, arguments, call, edge, reason, received};
use super::role_held_calls::decide_with;

const HELD_TOOL: &str = "held_tool";
const DENIED_TOOL: &str = "denied_tool";

const GOVERNED: &str = "governance:
  mode: enforce
  policies:
    - id: tool_blocklist
      patterns: [\"denied_tool\"]
    - id: require_approval
      patterns: [\"held_tool\"]
      hold_seconds: 1
      expiry_seconds: 60
";

async fn governed_edge() -> Result<Edge> {
    let edge = edge(&["held"], Composition::OwnDatabase).await?;
    systemprompt_test_fixtures::apply_governance(&edge.ctx, GOVERNED).await?;
    Ok(edge)
}

async fn post_as(
    edge: &Edge,
    who: &(UserId, String),
    agent: AgentName,
    body: String,
) -> Result<Value> {
    post_with(edge, who, (agent, UserType::User), body).await
}

async fn post_with(
    edge: &Edge,
    who: &(UserId, String),
    (agent, user_type): (AgentName, UserType),
    body: String,
) -> Result<Value> {
    let server = &edge.servers[0].name;
    let mut request = Request::builder()
        .method("POST")
        .uri(format!("/{server}/mcp"))
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {}", who.1))
        .body(Body::from(body))?;
    let context = RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        agent,
        Actor::user(who.0.clone()),
    )
    .with_auth_token(JwtToken::new(who.1.clone()))
    .with_user_type(user_type);
    request.extensions_mut().insert(context);
    let response =
        super::common::with_config(super::common::mcp_proxy_router(&edge.ctx), &edge.ctx)
            .oneshot(request)
            .await?;
    let (status, body) = body_to_string(response).await?;
    assert_eq!(status, http::StatusCode::OK, "{body}");
    Ok(serde_json::from_str(&body).unwrap_or(Value::Null))
}

fn a2a_agent() -> Result<AgentName> {
    Ok(AgentName::try_new("a2a-agent")?)
}

fn pending_call(answer: &Value) -> CallId {
    assert_eq!(answer["error"]["code"], json!(-32002), "{answer}");
    assert_eq!(reason(answer), "approval_pending", "{answer}");
    CallId::new(
        answer["error"]["data"]["call_id"]
            .as_str()
            .expect("a pending answer names its held call"),
    )
}

#[tokio::test]
async fn a_direct_callers_call_under_a_deny_rule_is_refused_before_the_server() -> Result<()> {
    let edge = governed_edge().await?;
    let who = alice(&edge).await?;

    let answer = post_as(
        &edge,
        &who,
        AgentName::system(),
        call(1, DENIED_TOOL, &arguments(), None),
    )
    .await?;

    assert_eq!(reason(&answer), "policy_denied", "{answer}");
    assert!(received(&edge.servers[0]).await.is_empty());
    Ok(())
}

#[tokio::test]
async fn an_a2a_agents_held_call_runs_once_after_its_owners_allow() -> Result<()> {
    let edge = governed_edge().await?;
    let who = alice(&edge).await?;
    let held = || call(1, HELD_TOOL, &arguments(), None);

    let first = pending_call(&post_as(&edge, &who, a2a_agent()?, held()).await?);
    let rejoined = pending_call(&post_as(&edge, &who, a2a_agent()?, held()).await?);
    assert_eq!(
        first, rejoined,
        "a retry with the same arguments rejoins the held call"
    );
    assert!(received(&edge.servers[0]).await.is_empty());

    decide_with(
        &edge.ledger,
        (&who.0, &first),
        ApprovalDecision::Allow,
        &arguments(),
    )
    .await?;
    let admitted = post_as(&edge, &who, a2a_agent()?, held()).await?;
    assert!(admitted.get("error").is_none(), "{admitted}");
    assert_eq!(received(&edge.servers[0]).await.len(), 1);

    let again = pending_call(&post_as(&edge, &who, a2a_agent()?, held()).await?);
    assert_ne!(again, first, "a spent allow admits no second call");
    assert_eq!(received(&edge.servers[0]).await.len(), 1);
    Ok(())
}

#[tokio::test]
async fn another_users_decision_admits_no_held_call() -> Result<()> {
    let edge = governed_edge().await?;
    let who = alice(&edge).await?;
    let bob = alice(&edge).await?;
    let held = || call(1, HELD_TOOL, &arguments(), None);

    let pending = pending_call(&post_as(&edge, &who, a2a_agent()?, held()).await?);
    let decided = decide_with(
        &edge.ledger,
        (&bob.0, &pending),
        ApprovalDecision::Allow,
        &arguments(),
    )
    .await;
    assert!(decided.is_err(), "another user cannot decide the held call");

    let still = pending_call(&post_as(&edge, &who, a2a_agent()?, held()).await?);
    assert_eq!(still, pending);
    assert!(received(&edge.servers[0]).await.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_direct_callers_frame_that_is_not_a_tool_call_passes_and_a_batched_call_does_not()
-> Result<()> {
    let edge = governed_edge().await?;
    let who = alice(&edge).await?;
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});

    let passed = post_as(&edge, &who, AgentName::system(), init.to_string()).await?;
    assert!(passed.get("error").is_none(), "{passed}");
    assert_eq!(received(&edge.servers[0]).await.len(), 1);

    let batch = format!("[{}]", call(2, HELD_TOOL, &arguments(), None));
    let refused = post_as(&edge, &who, AgentName::system(), batch).await?;
    assert_eq!(reason(&refused), "batched_tool_call", "{refused}");
    assert_eq!(received(&edge.servers[0]).await.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_anonymous_callers_tool_call_is_refused_before_the_server_and_holds_nothing()
-> Result<()> {
    let edge = governed_edge().await?;
    let who = alice(&edge).await?;
    let anonymous = || (AgentName::system(), UserType::Anon);

    for tool in [HELD_TOOL, DENIED_TOOL, "open_tool"] {
        let refused =
            post_with(&edge, &who, anonymous(), call(1, tool, &arguments(), None)).await?;
        assert_eq!(reason(&refused), "caller_unidentified", "{tool}: {refused}");
    }
    assert!(received(&edge.servers[0]).await.is_empty());

    let held = pending_call(
        &post_as(
            &edge,
            &who,
            a2a_agent()?,
            call(1, HELD_TOOL, &arguments(), None),
        )
        .await?,
    );
    decide_with(
        &edge.ledger,
        (&who.0, &held),
        ApprovalDecision::Allow,
        &arguments(),
    )
    .await?;
    let still_refused = post_with(
        &edge,
        &who,
        anonymous(),
        call(1, HELD_TOOL, &arguments(), None),
    )
    .await?;
    assert_eq!(
        reason(&still_refused),
        "caller_unidentified",
        "{still_refused}"
    );
    assert!(received(&edge.servers[0]).await.is_empty());

    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
    let passed = post_with(&edge, &who, anonymous(), init.to_string()).await?;
    assert!(passed.get("error").is_none(), "{passed}");
    assert_eq!(received(&edge.servers[0]).await.len(), 1);
    Ok(())
}
