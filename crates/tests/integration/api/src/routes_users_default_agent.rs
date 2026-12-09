//! The caller's own default agent under `/me/default-agent`: none stored reads
//! `null`; a person sets an agent they may use, reads it back and clears it;
//! an unknown or disabled agent is refused with 400, an agent requiring the
//! admin scope with 403 for a plain user, a body naming another user with 400;
//! a stored agent later withheld reads `null`; and one person never reads or
//! changes another's.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request};
use axum::routing::get;
use axum::{Extension, Router};
use serde_json::{Value, json};
use systemprompt_identifiers::{AgentName, ContextId, ServiceName, SessionId, TraceId, UserId};
use systemprompt_identity_entry::http::users::{SessionsState, default_agent};
use systemprompt_models::RequestContext;
use systemprompt_test_fixtures::{seed_user_row, unique_user_id};
use systemprompt_traits::{
    AgentInfo, AgentRegistryProvider, DynSignInSessions, RegistryError, ServiceOAuthConfig,
};
use systemprompt_users::{DeviceCertService, UserRepository, UserService};
use tower::ServiceExt;

use super::common::{empty_get, read_json, setup_ctx};

struct Agents;

fn info(name: &str, enabled: bool, scopes: &[&str]) -> AgentInfo {
    AgentInfo {
        name: name.to_owned(),
        port: 0,
        enabled,
        oauth: ServiceOAuthConfig {
            required: !scopes.is_empty(),
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            audience: String::new(),
            ema: false,
        },
    }
}

impl AgentRegistryProvider for Agents {
    fn get_agent(&self, name: &str) -> Result<AgentInfo, RegistryError> {
        match name {
            "writer" => Ok(info(name, true, &["user"])),
            "open" => Ok(info(name, true, &[])),
            "ops" => Ok(info(name, true, &["admin"])),
            "retired" => Ok(info(name, false, &[])),
            _ => Err(RegistryError::NotFound {
                service: ServiceName::try_new(name).expect("service name"),
            }),
        }
    }

    fn list_enabled_agents(&self) -> Result<Vec<AgentInfo>, RegistryError> {
        Ok(vec![
            info("writer", true, &["user"]),
            info("open", true, &[]),
            info("ops", true, &["admin"]),
        ])
    }

    fn get_default_agent(&self) -> Result<AgentInfo, RegistryError> {
        Ok(info("writer", true, &["user"]))
    }
}

struct Fixture {
    sessions: DynSignInSessions,
    users: Arc<UserRepository>,
}

impl Fixture {
    fn app(&self, caller: RequestContext) -> Router {
        let agents: Arc<dyn AgentRegistryProvider> = Arc::new(Agents);
        let state = SessionsState {
            sessions: Arc::clone(&self.sessions),
            users: UserService::new(Arc::clone(&self.users)),
            devices: DeviceCertService::new(Arc::clone(&self.users)),
            agents: Some(agents),
        };
        Router::new()
            .route(
                "/me/default-agent",
                get(default_agent::get_mine)
                    .put(default_agent::set_mine)
                    .delete(default_agent::clear_mine),
            )
            .with_state(state)
            .layer(Extension(caller))
    }

    async fn person(&self, pool: &systemprompt_database::DbPool, prefix: &str) -> UserId {
        let user = unique_user_id(prefix);
        seed_user_row(
            pool,
            &user,
            &format!("{}@default-agent.invalid", user.as_str()),
        )
        .await
        .expect("seed user");
        user
    }

    async fn stored(&self, user: &UserId) -> Option<AgentName> {
        self.users
            .default_agent(user)
            .await
            .expect("read default agent")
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
        AgentName::try_new("default-agent").expect("agent name"),
        systemprompt_identifiers::Actor::user(user.clone()),
    )
}

fn with_body(method: Method, uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .expect("request build")
}

fn delete(uri: &str) -> Request<Body> {
    Request::builder()
        .method(Method::DELETE)
        .uri(uri)
        .body(Body::empty())
        .expect("request build")
}

async fn send(app: Router, request: Request<Body>) -> (u16, Value) {
    let response = app.oneshot(request).await.expect("response");
    let status = response.status().as_u16();
    (status, read_json(response).await.unwrap_or(Value::Null))
}

fn named(agent: &str) -> AgentName {
    AgentName::try_new(agent).expect("agent name")
}

#[tokio::test]
async fn a_person_sets_reads_and_clears_their_own_default_agent() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "default-agent-set").await;
    let app = || fx.app(caller(&alice));

    let (status, body) = send(app(), empty_get("/me/default-agent")).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"agent": null}));

    let (status, body) = send(
        app(),
        with_body(Method::PUT, "/me/default-agent", r#"{"agent":"writer"}"#),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, json!({"agent": "writer"}));
    assert_eq!(fx.stored(&alice).await, Some(named("writer")));

    let (status, body) = send(app(), empty_get("/me/default-agent")).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"agent": "writer"}));

    let (status, body) = send(
        app(),
        with_body(Method::PUT, "/me/default-agent", r#"{"agent":"open"}"#),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(fx.stored(&alice).await, Some(named("open")));

    let (status, body) = send(app(), delete("/me/default-agent")).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"agent": null}));
    assert_eq!(fx.stored(&alice).await, None);
}

#[tokio::test]
async fn an_agent_the_caller_may_not_use_is_refused_and_nothing_is_stored() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "default-agent-refused").await;

    for (body, expected) in [
        (r#"{"agent":"nobody"}"#, 400),
        (r#"{"agent":"retired"}"#, 400),
        (r#"{"agent":"ops"}"#, 403),
        (r#"{"agent":"unknown"}"#, 400),
        (r#"{"agent":""}"#, 400),
        (r#"{"agent":null}"#, 400),
        (r#"{}"#, 400),
        ("not json", 400),
    ] {
        let (status, _) = send(
            fx.app(caller(&alice)),
            with_body(Method::PUT, "/me/default-agent", body),
        )
        .await;
        assert_eq!(status, expected, "{body}");
    }
    assert_eq!(fx.stored(&alice).await, None);
}

#[tokio::test]
async fn a_stored_agent_the_caller_may_no_longer_use_reads_null() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "default-agent-withheld").await;
    fx.users
        .set_default_agent(&alice, &named("ops"))
        .await
        .expect("store an admin agent directly");

    let (status, body) = send(fx.app(caller(&alice)), empty_get("/me/default-agent")).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"agent": null}));
}

#[tokio::test]
async fn a_person_can_neither_read_nor_change_another_persons_default_agent() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "default-agent-alice").await;
    let bob = fx.person(&pool, "default-agent-bob").await;
    fx.users
        .set_default_agent(&bob, &named("writer"))
        .await
        .expect("bob's default");

    let body = format!(r#"{{"agent":"open","user_id":"{}"}}"#, bob.as_str());
    let (status, _) = send(
        fx.app(caller(&alice)),
        with_body(Method::PUT, "/me/default-agent", &body),
    )
    .await;
    assert_eq!(status, 400, "a body naming a user is refused");

    let uri = format!("/me/default-agent?user_id={}", bob.as_str());
    let (status, body) = send(fx.app(caller(&alice)), empty_get(&uri)).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"agent": null}));

    let (status, _) = send(fx.app(caller(&alice)), delete(&uri)).await;
    assert_eq!(status, 200);
    assert_eq!(fx.stored(&bob).await, Some(named("writer")));
}
