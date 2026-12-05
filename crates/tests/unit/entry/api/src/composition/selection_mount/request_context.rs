//! The two protection layers that read the request context, through a real
//! mount: a cross-site cookie request to a stepped-up route gets the
//! same-origin `403`, not the step-up's `401`; a remote role's write to a
//! route the role hold does not map gets the role gate's refusal while a
//! mapped one passes; a remote role's write to the folder base is refused
//! though its relative template is a mapped one, since the role hold reads
//! the full matched path; and a mount that drops either word answers
//! otherwise.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use systemprompt_extension::ProtectionLayer;
use systemprompt_extension::router::{RouteSet, RouteSetBuilder, StepUp, StepUpWindow};
use systemprompt_identifiers::{Actor, AgentName, ContextId, SessionId, TraceId, UserId};
use systemprompt_manifest::profile::UiSessionConfig;
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::role_purpose;
use systemprompt_security::http::EdgeConfigView;

use super::super::forge::{PLAIN_LIMITS, ProbeState, ok};
use super::{documents, folders, mount, send, spec};

const SITE: &str = "https://site.example";

fn context() -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("test").expect("valid AgentName"),
        Actor::user(UserId::new("00000000-0000-4000-8000-000000000001")),
    )
}

fn stale_cookie_session() -> RequestContext {
    let max_age = UiSessionConfig::default().step_up_max_age_secs;
    context()
        .with_browser_session()
        .with_cookie_transport()
        .with_ui_session(chrono::Utc::now().timestamp() - (max_age + 60))
}

fn request(method: http::Method, uri: &str, ctx: RequestContext) -> Request {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("sec-fetch-site", "cross-site")
        .header(http::header::ORIGIN, "https://elsewhere.example")
        .body(Body::empty())
        .expect("valid request");
    request.extensions_mut().insert(ctx);
    request.extensions_mut().insert(Arc::new(EdgeConfigView {
        api_external_url: SITE.to_owned(),
        advertise_url: None,
        trusted_proxies: Vec::new(),
    }));
    request
}

fn stepped_delete(builder: RouteSetBuilder<ProbeState>) -> RouteSet {
    builder
        .route(http::Method::DELETE, "/{id}", ok, spec(PLAIN_LIMITS))
        .step_up(StepUp::RecentSignIn(StepUpWindow::UiSession))
        .build()
}

#[tokio::test]
async fn a_cross_site_cookie_request_to_a_stepped_up_route_gets_the_same_origin_refusal() {
    let scoped = mount(stepped_delete(
        documents().layer(ProtectionLayer::SameOriginActorScope),
    ))
    .await
    .expect("the scoped set mounts");
    let refused = send(
        scoped,
        request(
            http::Method::DELETE,
            "/api/v1/documents/doc-1",
            stale_cookie_session(),
        ),
    )
    .await;
    assert_eq!(
        refused.status(),
        StatusCode::FORBIDDEN,
        "the same-origin scope sits outside the step-up, so its 403 answers first"
    );
    let unscoped = mount(stepped_delete(documents()))
        .await
        .expect("the unscoped set mounts");
    assert_eq!(
        send(
            unscoped,
            request(
                http::Method::DELETE,
                "/api/v1/documents/doc-1",
                stale_cookie_session(),
            ),
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED,
        "without the word the same request meets the step-up's challenge"
    );
}

fn role() -> RequestContext {
    context().with_caller_purpose(role_purpose(&ContextId::generate()))
}

fn role_routes(builder: RouteSetBuilder<ProbeState>) -> RouteSet {
    builder
        .route(http::Method::POST, "/{id}/copy", ok, spec(PLAIN_LIMITS))
        .route(http::Method::POST, "/{id}/edits", ok, spec(PLAIN_LIMITS))
        .build()
}

fn role_write(uri: &str) -> Request {
    let mut request = Request::post(uri)
        .body(Body::empty())
        .expect("valid request");
    request.extensions_mut().insert(role());
    request
}

#[tokio::test]
async fn a_role_write_to_an_unmapped_route_gets_the_role_gate_refusal() {
    let held = mount(role_routes(documents().layer(ProtectionLayer::RoleHold)))
        .await
        .expect("the held set mounts");
    let refused = send(held.clone(), role_write("/api/v1/documents/doc-1/copy")).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    let body = axum::body::to_bytes(refused.into_body(), 64 * 1024)
        .await
        .expect("the refusal body reads");
    assert!(
        String::from_utf8_lossy(&body).contains("write_not_holdable"),
        "the role gate names its refusal"
    );
    assert_eq!(
        send(held, role_write("/api/v1/documents/doc-1/edits"))
            .await
            .status(),
        StatusCode::OK,
        "negative control: a mapped write reaches its route through the matched path"
    );
    let open = mount(role_routes(documents()))
        .await
        .expect("the unheld set mounts");
    assert_eq!(
        send(open, role_write("/api/v1/documents/doc-1/copy"))
            .await
            .status(),
        StatusCode::OK,
        "without the word the role's write reaches the route"
    );
}

fn folder_create(builder: RouteSetBuilder<ProbeState>) -> RouteSet {
    builder
        .route(http::Method::POST, "/", ok, spec(PLAIN_LIMITS))
        .build()
}

#[tokio::test]
async fn a_role_write_to_the_folder_base_is_refused_though_its_relative_template_is_mapped() {
    let held = mount(folder_create(folders().layer(ProtectionLayer::RoleHold)))
        .await
        .expect("the held folder set mounts");
    let refused = send(held, role_write("/api/v1/document-folders")).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    let body = axum::body::to_bytes(refused.into_body(), 64 * 1024)
        .await
        .expect("the refusal body reads");
    assert!(
        String::from_utf8_lossy(&body).contains("write_not_holdable"),
        "the role hold reads the full template, which no mapped write matches"
    );
    let open = mount(folder_create(folders()))
        .await
        .expect("the unheld folder set mounts");
    assert_eq!(
        send(open, role_write("/api/v1/document-folders"))
            .await
            .status(),
        StatusCode::OK,
        "without the word the role's write reaches the route"
    );
}
