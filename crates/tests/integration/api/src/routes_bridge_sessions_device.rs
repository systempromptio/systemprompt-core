//! A device's session routes (`/v1/bridge/sessions`) on the real gateway
//! mount over a profile that admits device sessions: the device the bridge
//! credential and the enrolled device credential name together publishes its
//! own session and reads its control queue. Another device of the same user
//! is refused the session as if it were absent (400 `publish_unopened`), a
//! user who presents no
//! device credential is refused every route (403 `device_required`), a
//! device credential of another user is refused as a bad credential (401),
//! and a Remote role's credential is refused by the role gate (403). A
//! refused device credential is logged with its reason kind, which the
//! response does not carry beyond `invalid_device_credential`.

use crate::served_gateway::served_gateway;
use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::Utc;
use systemprompt_identifiers::headers::DEVICE_CREDENTIAL;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId};
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, StepStartedPayload,
};
use systemprompt_models::sessions::{
    ExecutionMode, PublishBatch, SessionCursor, SessionCustomEvent, SessionEvent,
    SessionOpenedPayload, SessionProvenance, TurnIndex, role_purpose,
};
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_app_context_admitting_device_sessions, seed_bridge_credential,
    test_db_pool,
};
use systemprompt_users::{
    ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, IssueApiKeyParams,
};
use tower::ServiceExt;
use tracing_subscriber::prelude::*;

use super::common::edge_view;

pub(super) struct Enrolled {
    pub(super) device_id: DeviceId,
    credential: String,
}

pub(super) async fn mounted() -> Result<(
    Router,
    systemprompt_database::DbPool,
    std::sync::Arc<AppContext>,
)> {
    let bootstrap = ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let ctx = fixture_app_context_admitting_device_sessions(
        &bootstrap.database_url,
        super::common::reference_admitted(&[])?,
    )
    .await?;
    let gateway = served_gateway(&ctx)?.layer(axum::Extension(edge_view(&ctx)));
    Ok((
        Router::new().nest(ApiPaths::GATEWAY_BASE, gateway),
        pool,
        ctx,
    ))
}

pub(super) async fn send(
    app: &Router,
    method: Method,
    path: &str,
    headers: &[(&str, String)],
    body: String,
) -> Result<(StatusCode, serde_json::Value)> {
    let mut builder = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        builder = builder.header(*name, value);
    }
    let request = builder
        .header("content-type", "application/json")
        .body(Body::from(body))?;
    let response = app.clone().oneshot(request).await?;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await?;
    Ok((
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    ))
}

pub(super) async fn enrol(app: &Router, jwt: &str, label: &str) -> Result<Enrolled> {
    let fingerprint = systemprompt_models::feedback::ContentDigest::of(
        format!("device-{}", uuid::Uuid::new_v4()).as_bytes(),
    )
    .as_str()
    .to_owned();
    let body = serde_json::json!({"fingerprint": fingerprint, "label": label}).to_string();
    let (status, enrolled) = send(
        app,
        Method::POST,
        ApiPaths::BRIDGE_DEVICE,
        &[("authorization", format!("Bearer {jwt}"))],
        body,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "enrolment: {enrolled}");
    Ok(Enrolled {
        device_id: DeviceId::try_new(enrolled["device_id"].as_str().expect("device id"))
            .expect("device id"),
        credential: enrolled["credential"]
            .as_str()
            .expect("credential")
            .to_owned(),
    })
}

pub(super) fn as_device(jwt: &str, device: &Enrolled) -> Vec<(&'static str, String)> {
    vec![
        ("authorization", format!("Bearer {jwt}")),
        (DEVICE_CREDENTIAL, device.credential.clone()),
    ]
}

pub(super) fn events_path(context_id: &ContextId) -> String {
    ApiPaths::BRIDGE_SESSION_EVENTS_ROUTE.replace("{context_id}", context_id.as_str())
}

fn opening(device_id: &DeviceId) -> String {
    let custom = SessionCustomEvent::SessionOpened(SessionOpenedPayload {
        mode: ExecutionMode::Unrestricted,
        provenance: SessionProvenance::Device {
            device_id: device_id.clone(),
        },
        agent: Some(AgentName::new("developer")),
    });
    let generic: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(&custom).expect("custom")).expect("generic");
    let opened = SessionEvent {
        seq: SessionCursor(0),
        turn: TurnIndex(0),
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(generic)),
        },
    };
    let step = SessionEvent {
        seq: SessionCursor(1),
        turn: TurnIndex(0),
        event: AgUiEvent::StepStarted {
            timestamp: Utc::now(),
            payload: StepStartedPayload {
                step_name: "step-1".to_owned(),
            },
        },
    };
    serde_json::to_string(&PublishBatch {
        events: vec![opened, step],
    })
    .expect("batch")
}

#[tokio::test]
async fn a_device_publishes_its_own_session_and_reads_its_queue() -> Result<()> {
    let (app, pool, _ctx) = mounted().await?;
    let user = seed_bridge_credential(&pool, "device-session@example.invalid").await?;
    let device = enrol(&app, user.jwt.as_str(), "laptop").await?;
    let context_id = ContextId::generate();
    let headers = as_device(user.jwt.as_str(), &device);
    let batch = opening(&device.device_id);

    let (status, ack) = send(
        &app,
        Method::POST,
        &events_path(&context_id),
        &headers,
        batch.clone(),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{ack}");
    assert_eq!(ack["acknowledged"], 1, "{ack}");

    let (status, resent) = send(
        &app,
        Method::POST,
        &events_path(&context_id),
        &headers,
        batch,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "a resend is skipped: {resent}");
    assert_eq!(resent["acknowledged"], 1, "{resent}");

    let (status, queue) = send(
        &app,
        Method::GET,
        ApiPaths::BRIDGE_SESSION_CONTROL,
        &headers,
        String::new(),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{queue}");
    assert!(queue["commands"].is_array(), "{queue}");

    let (status, body) = send(
        &app,
        Method::POST,
        ApiPaths::BRIDGE_SESSION_CONTROL_ACK,
        &headers,
        r#"{"through":0}"#.to_owned(),
    )
    .await?;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    Ok(())
}

#[tokio::test]
async fn another_device_of_the_same_user_is_refused_the_session() -> Result<()> {
    let (app, pool, _ctx) = mounted().await?;
    let user = seed_bridge_credential(&pool, "device-session-two@example.invalid").await?;
    let first = enrol(&app, user.jwt.as_str(), "laptop").await?;
    let second = enrol(&app, user.jwt.as_str(), "desktop").await?;
    let context_id = ContextId::generate();
    let (status, ack) = send(
        &app,
        Method::POST,
        &events_path(&context_id),
        &as_device(user.jwt.as_str(), &first),
        opening(&first.device_id),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{ack}");

    let (status, body) = send(
        &app,
        Method::POST,
        &events_path(&context_id),
        &as_device(user.jwt.as_str(), &second),
        opening(&first.device_id),
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("publish_unopened"), "{body}");
    Ok(())
}

#[tokio::test]
async fn a_caller_with_no_device_credential_is_refused_every_route() -> Result<()> {
    let (app, pool, _ctx) = mounted().await?;
    let user = seed_bridge_credential(&pool, "device-session-none@example.invalid").await?;
    let bearer = [("authorization", format!("Bearer {}", user.jwt.as_str()))];
    let context_id = ContextId::generate();
    for (method, path, body) in [
        (
            Method::POST,
            events_path(&context_id),
            r#"{"events":[]}"#.to_owned(),
        ),
        (
            Method::GET,
            ApiPaths::BRIDGE_SESSION_CONTROL.to_owned(),
            String::new(),
        ),
        (
            Method::POST,
            ApiPaths::BRIDGE_SESSION_CONTROL_ACK.to_owned(),
            r#"{"through":0}"#.to_owned(),
        ),
    ] {
        let (status, refused) = send(&app, method, &path, &bearer, body).await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {refused}");
        assert!(
            refused.to_string().contains("device_required"),
            "{path}: {refused}"
        );
    }
    Ok(())
}

#[derive(Clone, Default)]
struct LogLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for LogLines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("log buffer").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogLines {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl LogLines {
    fn rejection_reasons(&self) -> Vec<String> {
        String::from_utf8(self.0.lock().expect("log buffer").clone())
            .expect("UTF-8 logs")
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|event| event["fields"]["message"] == "device credential rejected")
            .map(|event| {
                event["fields"]["reason"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect()
    }
}

fn capture() -> (LogLines, tracing::subscriber::DefaultGuard) {
    let logs = LogLines::default();
    let subscriber = tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .json()
            .with_writer(logs.clone()),
    );
    let guard = tracing::subscriber::set_default(subscriber);
    (logs, guard)
}

#[tokio::test(flavor = "current_thread")]
async fn a_malformed_device_credential_is_logged_as_malformed() -> Result<()> {
    let (logs, _guard) = capture();
    let (app, pool, _ctx) = mounted().await?;
    let user = seed_bridge_credential(&pool, "device-session-malformed@example.invalid").await?;
    let (status, body) = send(
        &app,
        Method::GET,
        ApiPaths::BRIDGE_SESSION_CONTROL,
        &[
            ("authorization", format!("Bearer {}", user.jwt.as_str())),
            (DEVICE_CREDENTIAL, "not-a-device-credential".to_owned()),
        ],
        String::new(),
    )
    .await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert!(
        body.to_string().contains("invalid_device_credential"),
        "{body}"
    );
    assert!(!body.to_string().contains("malformed"), "{body}");
    assert_eq!(logs.rejection_reasons(), vec!["malformed".to_owned()]);
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn a_device_credential_of_another_user_is_refused() -> Result<()> {
    let (logs, _guard) = capture();
    let (app, pool, _ctx) = mounted().await?;
    let owner = seed_bridge_credential(&pool, "device-session-owner@example.invalid").await?;
    let other = seed_bridge_credential(&pool, "device-session-other@example.invalid").await?;
    let device = enrol(&app, owner.jwt.as_str(), "owned laptop").await?;
    let (status, body) = send(
        &app,
        Method::POST,
        &events_path(&ContextId::generate()),
        &as_device(other.jwt.as_str(), &device),
        opening(&device.device_id),
    )
    .await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert!(
        body.to_string().contains("invalid_device_credential"),
        "{body}"
    );
    assert!(!body.to_string().contains("other_user"), "{body}");
    assert_eq!(logs.rejection_reasons(), vec!["other_user".to_owned()]);
    Ok(())
}

#[tokio::test]
async fn a_remote_roles_credential_is_refused() -> Result<()> {
    let (app, pool, ctx) = mounted().await?;
    let uniq = uuid::Uuid::new_v4();
    let user = systemprompt_identifiers::UserId::new(uniq.to_string());
    systemprompt_test_fixtures::seed_user_row(
        &pool,
        &user,
        &format!("role-{uniq}@example.invalid"),
    )
    .await?;
    let purpose = role_purpose(&ContextId::generate());
    let issued = ApiKeyService::new(
        systemprompt_test_fixtures::user_repository(&ctx),
        ApiKeyLifetime::unbounded(),
    )
    .issue(IssueApiKeyParams {
        user_id: &user,
        name: "remote role",
        expires_at: None,
        limits: &ApiKeyLimits::default(),
        scopes: &[],
        purpose: Some(&purpose),
        kind: ApiKeyKind::User,
    })
    .await?;
    let headers = [("authorization", format!("Bearer {}", issued.secret))];
    for (method, path) in [
        (Method::POST, events_path(&ContextId::generate())),
        (Method::GET, ApiPaths::BRIDGE_SESSION_CONTROL.to_owned()),
        (
            Method::POST,
            ApiPaths::BRIDGE_SESSION_CONTROL_ACK.to_owned(),
        ),
    ] {
        let (status, body) = send(&app, method, &path, &headers, "{}".to_owned()).await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {body}");
    }
    Ok(())
}
