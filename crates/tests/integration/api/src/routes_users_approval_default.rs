//! The caller's own approval default under `/me/approval-default`: a person
//! with no stored value reads `follow_rules`, sets their own and reads it
//! back, can name no other person (a body naming a user is refused and the
//! query string is not read), and an unknown value is refused with 400. The
//! held-call ledger the MCP proxy asks answers the same value for the owner.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request};
use axum::routing::get;
use axum::{Extension, Router};
use serde_json::{Value, json};
use systemprompt_identifiers::{AgentName, ContextId, SessionId, TraceId, UserId};
use systemprompt_identity_entry::http::users::{SessionsState, approval_default};
use systemprompt_models::RequestContext;
use systemprompt_test_fixtures::{seed_user_row, unique_user_id};
use systemprompt_traits::{ApprovalDefault, DynSignInSessions, HeldCallLedger};
use systemprompt_users::{DeviceCertService, UserRepository, UserService};
use tower::ServiceExt;

use super::common::{empty_get, read_json, setup_ctx};

struct Fixture {
    sessions: DynSignInSessions,
    users: Arc<UserRepository>,
}

impl Fixture {
    fn app(&self, caller: RequestContext) -> Router {
        let state = SessionsState {
            sessions: Arc::clone(&self.sessions),
            users: UserService::new(Arc::clone(&self.users)),
            devices: DeviceCertService::new(Arc::clone(&self.users)),
            agents: None,
        };
        Router::new()
            .route(
                "/me/approval-default",
                get(approval_default::get_mine).put(approval_default::set_mine),
            )
            .with_state(state)
            .layer(Extension(caller))
    }

    async fn person(&self, pool: &systemprompt_database::DbPool, prefix: &str) -> UserId {
        let user = unique_user_id(prefix);
        seed_user_row(
            pool,
            &user,
            &format!("{}@approval-default.invalid", user.as_str()),
        )
        .await
        .expect("seed user");
        user
    }

    async fn stored(&self, user: &UserId) -> ApprovalDefault {
        self.users
            .approval_default(user)
            .await
            .expect("read approval default")
    }
}

async fn fixture() -> (systemprompt_database::DbPool, Fixture) {
    let (pool, ctx) = setup_ctx().await.expect("context");
    let sessions =
        systemprompt_traits::AppContext::session_provider(&*ctx).expect("session provider");
    let users = Arc::new(UserRepository::new(&pool));
    (pool, Fixture { sessions, users })
}

fn caller(user: &UserId) -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("approval-default").expect("agent name"),
        systemprompt_identifiers::Actor::user(user.clone()),
    )
}

fn put(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(Method::PUT)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .expect("request build")
}

async fn send(app: Router, request: Request<Body>) -> (u16, Value) {
    let response = app.oneshot(request).await.expect("response");
    let status = response.status().as_u16();
    (status, read_json(response).await.expect("body"))
}

#[tokio::test]
async fn a_person_with_no_stored_value_follows_the_rules() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "approval-default-absent").await;

    let (status, body) = send(fx.app(caller(&alice)), empty_get("/me/approval-default")).await;

    assert_eq!(status, 200);
    assert_eq!(body, json!({"approval_default": "follow_rules"}));
    assert_eq!(fx.stored(&alice).await, ApprovalDefault::FollowRules);
}

#[tokio::test]
async fn a_person_sets_their_own_value_and_reads_it_back() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "approval-default-set").await;
    let app = || fx.app(caller(&alice));

    let (status, body) = send(
        app(),
        put(
            "/me/approval-default",
            r#"{"approval_default":"ask_every_time"}"#,
        ),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"approval_default": "ask_every_time"}));

    let (status, body) = send(app(), empty_get("/me/approval-default")).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"approval_default": "ask_every_time"}));

    let (status, body) = send(
        app(),
        put(
            "/me/approval-default",
            r#"{"approval_default":"follow_rules"}"#,
        ),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"approval_default": "follow_rules"}));
    assert_eq!(fx.stored(&alice).await, ApprovalDefault::FollowRules);
}

#[tokio::test]
async fn an_unknown_value_is_refused_and_nothing_is_stored() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "approval-default-invalid").await;

    for body in [
        r#"{"approval_default":"never_ask"}"#,
        r#"{"approval_default":"ASK_EVERY_TIME"}"#,
        r#"{"approval_default":null}"#,
        r#"{}"#,
        "not json",
    ] {
        let (status, _) = send(fx.app(caller(&alice)), put("/me/approval-default", body)).await;
        assert_eq!(status, 400, "{body}");
    }
    assert_eq!(fx.stored(&alice).await, ApprovalDefault::FollowRules);
}

#[tokio::test]
async fn a_person_can_neither_read_nor_set_another_persons_value() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "approval-default-alice").await;
    let bob = fx.person(&pool, "approval-default-bob").await;
    fx.users
        .set_approval_default(&bob, ApprovalDefault::AskEveryTime)
        .await
        .expect("bob asks every time");

    let named = format!(
        r#"{{"approval_default":"ask_every_time","user_id":"{}"}}"#,
        bob.as_str()
    );
    let (status, _) = send(fx.app(caller(&alice)), put("/me/approval-default", &named)).await;
    assert_eq!(status, 400, "a body naming a user is refused");

    let uri = format!("/me/approval-default?user_id={}", bob.as_str());
    let (status, body) = send(fx.app(caller(&alice)), empty_get(&uri)).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"approval_default": "follow_rules"}));

    let (status, _) = send(
        fx.app(caller(&alice)),
        put(&uri, r#"{"approval_default":"follow_rules"}"#),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(fx.stored(&bob).await, ApprovalDefault::AskEveryTime);
    assert_eq!(fx.stored(&alice).await, ApprovalDefault::FollowRules);
}

#[tokio::test]
async fn the_held_call_ledger_answers_the_owners_own_value() {
    let (state, owner) = super::role_held_calls::ledger("approval-default-ledger")
        .await
        .expect("ledger");
    let other = unique_user_id("approval-default-ledger-other");
    let users = UserRepository::new(&state.pool);

    assert_eq!(
        state.held.approval_default(&owner).await.expect("read"),
        ApprovalDefault::FollowRules
    );
    users
        .set_approval_default(&owner, ApprovalDefault::AskEveryTime)
        .await
        .expect("set");
    assert_eq!(
        state.held.approval_default(&owner).await.expect("read"),
        ApprovalDefault::AskEveryTime
    );
    assert_eq!(
        state.held.approval_default(&other).await.expect("read"),
        ApprovalDefault::FollowRules
    );
}
