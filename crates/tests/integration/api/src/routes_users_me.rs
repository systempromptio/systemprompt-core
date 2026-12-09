//! The caller's own devices and sessions under `/me`: a person lists only
//! their own, ends their own (the current session included), and another
//! person's id answers 404 with the body an unknown id gets while the row it
//! names stays live.

use std::sync::Arc;

use axum::routing::{delete, get};
use axum::{Extension, Router};
use chrono::{Duration, Utc};
use systemprompt_identifiers::{AgentName, ContextId, SessionId, SessionSource, TraceId, UserId};
use systemprompt_identity_entry::http::users::{SessionsState, devices, sessions};
use systemprompt_models::RequestContext;
use systemprompt_test_fixtures::{seed_user_row, unique_user_id};
use systemprompt_traits::{CreateSessionInput, DynSignInSessions, SessionAnalytics};
use systemprompt_users::{
    DeviceCertService, EnrollDeviceCertServiceParams, UserRepository, UserService,
};
use tower::ServiceExt;
use uuid::Uuid;

use super::common::{empty_delete, empty_get, read_json, setup_ctx};

struct Fixture {
    sessions: DynSignInSessions,
    users: Arc<UserRepository>,
}

impl Fixture {
    fn state(&self) -> SessionsState {
        SessionsState {
            sessions: Arc::clone(&self.sessions),
            users: UserService::new(Arc::clone(&self.users)),
            devices: DeviceCertService::new(Arc::clone(&self.users)),
            agents: None,
        }
    }

    fn app(&self, caller: RequestContext) -> Router {
        Router::new()
            .route("/me/devices", get(devices::list_mine))
            .route("/me/devices/{id}", delete(devices::remove_mine))
            .route("/me/sessions", get(sessions::list_mine))
            .route("/me/sessions/{id}", delete(sessions::end_mine))
            .with_state(self.state())
            .layer(Extension(caller))
    }

    async fn person(&self, pool: &systemprompt_database::DbPool, prefix: &str) -> UserId {
        let user = unique_user_id(prefix);
        seed_user_row(pool, &user, &format!("{}@users-me.invalid", user.as_str()))
            .await
            .expect("seed user");
        user
    }

    async fn device(&self, user: &UserId) -> String {
        let fingerprint = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        DeviceCertService::new(Arc::clone(&self.users))
            .enroll(EnrollDeviceCertServiceParams {
                user_id: user,
                fingerprint: &fingerprint,
                label: "phone",
            })
            .await
            .expect("enrol device")
            .id
            .as_str()
            .to_owned()
    }

    async fn session(&self, user: &UserId) -> SessionId {
        let id = SessionId::generate();
        let analytics = SessionAnalytics {
            user_agent: Some("users-me-test/1.0".to_owned()),
            ..SessionAnalytics::default()
        };
        self.sessions
            .create_session(
                CreateSessionInput::new(
                    &id,
                    &analytics,
                    SessionSource::Web,
                    Utc::now() + Duration::hours(1),
                )
                .with_user_id(user),
            )
            .await
            .expect("create session");
        id
    }

    async fn is_live(&self, session: &SessionId) -> bool {
        self.sessions
            .find_active_session_by_id(session)
            .await
            .expect("find session")
            .is_some()
    }
}

async fn fixture() -> (systemprompt_database::DbPool, Fixture) {
    let (pool, ctx) = setup_ctx().await.expect("context");
    let sessions =
        systemprompt_traits::AppContext::session_provider(&*ctx).expect("session provider");
    let users = Arc::new(UserRepository::new(&pool));
    (pool, Fixture { sessions, users })
}

fn caller(user: &UserId, session: SessionId) -> RequestContext {
    RequestContext::new(
        session,
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("users-me").expect("agent name"),
        systemprompt_identifiers::Actor::user(user.clone()),
    )
}

async fn send(
    app: Router,
    request: axum::http::Request<axum::body::Body>,
) -> (u16, serde_json::Value) {
    let response = app.oneshot(request).await.expect("response");
    let status = response.status().as_u16();
    (status, read_json(response).await.expect("body"))
}

fn ids(list: &serde_json::Value) -> Vec<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|row| row["id"].as_str().expect("an id").to_owned())
        .collect()
}

fn refusal(body: &serde_json::Value) -> (serde_json::Value, serde_json::Value) {
    (body["code"].clone(), body["message"].clone())
}

#[tokio::test]
async fn a_person_lists_and_removes_only_their_own_devices() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "users-me-alice").await;
    let bob = fx.person(&pool, "users-me-bob").await;
    let mine = fx.device(&alice).await;
    let theirs = fx.device(&bob).await;
    let app = || fx.app(caller(&alice, SessionId::generate()));

    let (status, list) = send(app(), empty_get("/me/devices")).await;
    assert_eq!(status, 200);
    assert_eq!(ids(&list), vec![mine.clone()]);
    let row = &list[0];
    assert_eq!(row["label"], "phone");
    assert!(row.get("fingerprint").is_none(), "{row}");
    assert!(row.get("user_id").is_none(), "{row}");

    let (status, foreign) = send(app(), empty_delete(&format!("/me/devices/{theirs}"))).await;
    assert_eq!(status, 404);
    let (status, unknown) = send(app(), empty_delete("/me/devices/no-such-device")).await;
    assert_eq!(status, 404);
    assert_eq!(refusal(&foreign), refusal(&unknown));
    let bobs = DeviceCertService::new(Arc::clone(&fx.users))
        .list_for_user(&bob)
        .await
        .expect("bob's devices");
    assert!(
        bobs.iter()
            .any(|d| d.id.as_str() == theirs && d.is_active())
    );

    let (status, _) = send(app(), empty_delete(&format!("/me/devices/{mine}"))).await;
    assert_eq!(status, 204);
    let (_, list) = send(app(), empty_get("/me/devices")).await;
    assert!(ids(&list).is_empty());
    let (status, _) = send(app(), empty_delete(&format!("/me/devices/{mine}"))).await;
    assert_eq!(status, 404, "a revoked device is gone");
}

#[tokio::test]
async fn a_person_lists_and_ends_only_their_own_sessions() {
    let (pool, fx) = fixture().await;
    let alice = fx.person(&pool, "users-me-alice").await;
    let bob = fx.person(&pool, "users-me-bob").await;
    let current = fx.session(&alice).await;
    let other = fx.session(&alice).await;
    let theirs = fx.session(&bob).await;
    let app = || fx.app(caller(&alice, current.clone()));

    let (status, list) = send(app(), empty_get("/me/sessions")).await;
    assert_eq!(status, 200);
    let listed = ids(&list);
    assert!(listed.contains(&current.as_str().to_owned()), "{list}");
    assert!(listed.contains(&other.as_str().to_owned()), "{list}");
    assert!(!listed.contains(&theirs.as_str().to_owned()), "{list}");
    for row in list.as_array().expect("a list") {
        let is_current = row["id"] == current.as_str();
        assert_eq!(row["current"], is_current, "{row}");
        assert_eq!(row["user_agent"], "users-me-test/1.0", "{row}");
        assert!(row["expires_at"].is_string(), "{row}");
        assert!(row.get("fingerprint").is_none(), "{row}");
    }

    let (status, foreign) = send(
        app(),
        empty_delete(&format!("/me/sessions/{}", theirs.as_str())),
    )
    .await;
    assert_eq!(status, 404);
    let (status, unknown) = send(
        app(),
        empty_delete(&format!("/me/sessions/{}", SessionId::generate().as_str())),
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(refusal(&foreign), refusal(&unknown));
    assert!(
        fx.is_live(&theirs).await,
        "another person's session is untouched"
    );

    let (status, _) = send(
        app(),
        empty_delete(&format!("/me/sessions/{}", other.as_str())),
    )
    .await;
    assert_eq!(status, 204);
    assert!(!fx.is_live(&other).await);
    let (_, list) = send(app(), empty_get("/me/sessions")).await;
    assert!(!ids(&list).contains(&other.as_str().to_owned()), "{list}");

    let (status, _) = send(
        app(),
        empty_delete(&format!("/me/sessions/{}", current.as_str())),
    )
    .await;
    assert_eq!(status, 204, "the current session may be ended");
    assert!(!fx.is_live(&current).await);
}
