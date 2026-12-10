//! Fixtures shared by the suites: one deployment token authority, a relay
//! over the in-memory store with a settable clock, and a request helper.

use std::sync::{Arc, LazyLock, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::routing::{delete, get, post};
use chrono::{DateTime, Utc};
use serde_json::Value;
use systemprompt_identifiers::{AccessTokenId, SessionId, UserId};
use systemprompt_models::auth::{
    AuthenticatedUser, JwtAudience, Permission, TokenAuthority, UserJwtRequest,
};
use systemprompt_relay::clock::RelayClock;
use systemprompt_relay::ids::PeerId;
use systemprompt_relay_entry::paths::{
    DESKTOP_SOCKET, DEVICE, DEVICE_SOCKET, DEVICES, MOBILE_AUTHORIZE, MOBILE_DECISION,
    MOBILE_DISCOVERY, MOBILE_REFRESH, MOBILE_REVOKE, MOBILE_SESSION, MOBILE_TOKEN, PAIRING_CLAIM,
    PAIRINGS, RELAY_BASE,
};
use systemprompt_relay_entry::{RelayHttpState, http, mobile, ws};
use systemprompt_security::jwt::DeploymentTokenAuthority;
use systemprompt_security::keys::{SigningKeys, TokenSigningKey};
use systemprompt_traits::BackgroundTasks;
use tower::ServiceExt;

use crate::memory_store::MemoryStore;

pub(crate) const ISSUER: &str = "https://relay.test";

static AUTHORITY: LazyLock<Arc<DeploymentTokenAuthority>> = LazyLock::new(|| {
    let key = TokenSigningKey::generate_ed25519().expect("generate an Ed25519 key");
    let keys = SigningKeys::new(key, &[7; 32]).expect("build signing keys");
    Arc::new(DeploymentTokenAuthority::new(keys, ISSUER))
});

pub(crate) fn authority() -> Arc<dyn TokenAuthority> {
    let authority: Arc<DeploymentTokenAuthority> = Arc::clone(&AUTHORITY);
    authority
}

pub(crate) fn user(name: &str) -> UserId {
    UserId::try_new(name).expect("a user id")
}

pub(crate) fn peer(byte: u8) -> PeerId {
    PeerId::from_bytes([byte; 16])
}

/// A clock the suites move by hand.
#[derive(Debug)]
pub(crate) struct TestClock(pub(crate) Mutex<DateTime<Utc>>);

impl RelayClock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

impl TestClock {
    pub(crate) fn advance(&self, by: chrono::Duration) {
        let mut now = self.0.lock().unwrap();
        *now += by;
    }
}

/// One relay over memory.
pub(crate) struct Relay {
    pub(crate) store: Arc<MemoryStore>,
    pub(crate) clock: Arc<TestClock>,
    pub(crate) state: RelayHttpState,
    pub(crate) router: Router,
}

pub(crate) fn relay(users: &[&str]) -> Relay {
    relay_with(users, systemprompt_relay::RelayLimits::default())
}

pub(crate) fn relay_with(users: &[&str], limits: systemprompt_relay::RelayLimits) -> Relay {
    let store = Arc::new(MemoryStore::default());
    for name in users {
        store.add_user(&user(name));
    }
    let clock = Arc::new(TestClock(Mutex::new(Utc::now())));
    let state = RelayHttpState::builder(
        store.clone(),
        store.clone(),
        authority(),
        BackgroundTasks::new(),
    )
    .clock(clock.clone())
    .limits(limits)
    .build()
    .expect("valid limits");
    Relay {
        router: relay_router(state.clone()),
        store,
        clock,
        state,
    }
}

pub(crate) fn relay_router(state: RelayHttpState) -> Router {
    let routes = Router::new()
        .route(DESKTOP_SOCKET, get(ws::desktop_socket))
        .route(DEVICE_SOCKET, get(ws::device_socket))
        .route(PAIRINGS, post(http::pairings::create))
        .route(PAIRING_CLAIM, post(http::pairings::claim))
        .route(DEVICES, get(http::devices::list))
        .route(DEVICE, delete(http::devices::revoke))
        .route(MOBILE_DISCOVERY, get(mobile::token::discovery))
        .route(MOBILE_AUTHORIZE, get(mobile::authorize::show))
        .route(MOBILE_DECISION, post(mobile::authorize::decide))
        .route(MOBILE_TOKEN, post(mobile::token::exchange))
        .route(MOBILE_REFRESH, post(mobile::session::refresh))
        .route(MOBILE_SESSION, get(mobile::session::current))
        .route(MOBILE_REVOKE, post(mobile::session::revoke))
        .with_state(state);
    Router::new().nest(RELAY_BASE, routes)
}

pub(crate) fn person_token(name: &str, audience: Vec<JwtAudience>, browser: bool) -> String {
    let permissions = vec![Permission::User];
    authority()
        .mint_user_jwt(&UserJwtRequest {
            user: AuthenticatedUser::new(
                user(name),
                name.to_owned(),
                format!("{name}@example.test"),
                permissions.clone(),
            ),
            session_id: SessionId::generate(),
            jti: AccessTokenId::generate(),
            permissions,
            audience,
            ttl: chrono::Duration::minutes(30),
            client_id: None,
            purpose: None,
            plugin_id: None,
            interaction: None,
            browser_session: browser,
            ui_session: false,
            auth_time: browser.then(|| Utc::now().timestamp()),
        })
        .expect("mint a token")
}

pub(crate) fn desktop_token(name: &str) -> String {
    person_token(name, vec![JwtAudience::Bridge, JwtAudience::Mcp], false)
}

/// A route's answer.
pub(crate) struct Answer {
    pub(crate) status: StatusCode,
    pub(crate) headers: HeaderMap,
    pub(crate) body: String,
}

impl Answer {
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }

    pub(crate) fn location(&self) -> &str {
        self.headers
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }
}

pub(crate) async fn send(
    relay: &Relay,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<(&str, String)>,
) -> Answer {
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("{RELAY_BASE}{path}"));
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = match body {
        Some((kind, body)) => builder
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(body)),
        None => builder.body(Body::empty()),
    }
    .expect("a request");
    let response = relay
        .router
        .clone()
        .oneshot(request)
        .await
        .expect("a response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a body");
    Answer {
        status,
        headers,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

pub(crate) async fn with_bearer(
    relay: &Relay,
    method: Method,
    path: &str,
    token: &str,
    body: Option<String>,
) -> Answer {
    let bearer = format!("Bearer {token}");
    send(
        relay,
        method,
        path,
        &[("authorization", &bearer)],
        body.map(|body| ("application/json", body)),
    )
    .await
}
