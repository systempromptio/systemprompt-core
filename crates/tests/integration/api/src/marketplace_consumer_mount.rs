//! The `marketplace-http` consumer routes as the full server mounts them:
//! with `gateway-http` admitted the device-enrolment route is served and
//! refuses a caller without a device credential; with `gateway-http` disabled
//! there is no managed consumer to build them from, so they are not mounted
//! (404) although `marketplace-http` stays admitted and a sibling member's
//! route is served; with `gateway` disabled
//! the bridge views the catalogue is built from are absent, so no consumer
//! catalogue is conferred and `/api/v1/consumer/receipts` answers 404.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, header};
use systemprompt_api::services::server::setup_api_server;
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_app_context_with_extensions, fixture_config,
};
use tower::ServiceExt;

async fn context(admitted: Arc<systemprompt_extension::Admitted>) -> Arc<AppContext> {
    let boot = ensure_test_bootstrap();
    fixture_app_context_with_extensions(fixture_config(&boot.database_url), admitted)
        .await
        .expect("context builds")
}

async fn server(admitted: Arc<systemprompt_extension::Admitted>) -> Router {
    let ctx = context(admitted).await;
    serve(&ctx)
}

fn serve(ctx: &AppContext) -> Router {
    setup_api_server(
        ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(systemprompt_api::services::server::ReadinessState::new()),
    )
    .expect("server builds")
}

async fn enrol(app: &Router) -> u16 {
    post(app, ApiPaths::CONSUMER_DEVICE_ENROLLMENT).await
}

async fn post(app: &Router, path: &str) -> u16 {
    send(
        app,
        Request::builder()
            .method(Method::POST)
            .uri(path)
            .header("host", "127.0.0.1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .expect("request"),
    )
    .await
}

async fn get(app: &Router, path: &str) -> u16 {
    send(
        app,
        Request::builder()
            .method(Method::GET)
            .uri(path)
            .header("host", "127.0.0.1")
            .body(Body::empty())
            .expect("request"),
    )
    .await
}

async fn send(app: &Router, mut req: Request<Body>) -> u16 {
    req.extensions_mut().insert(ConnectInfo(
        "203.0.113.7:40000"
            .parse::<std::net::SocketAddr>()
            .expect("addr"),
    ));
    app.clone()
        .oneshot(req)
        .await
        .expect("response")
        .status()
        .as_u16()
}

#[tokio::test]
async fn the_consumer_routes_are_served_when_gateway_http_is_admitted() {
    let app =
        server(crate::common::reference_admitted(&[]).expect("the reference composition admits"))
            .await;
    assert_ne!(enrol(&app).await, 404, "the enrolment route is mounted");
}

#[tokio::test]
async fn the_consumer_routes_are_not_mounted_without_gateway_http() {
    let app = server(
        crate::common::reference_admitted(&[ExtensionId::new("gateway-http")])
            .expect("the reference composition admits without gateway-http"),
    )
    .await;
    assert_eq!(
        get(&app, "/.well-known/agent-cards").await,
        200,
        "a sibling member's route is served, so the server mounts member route sets"
    );
    assert_eq!(enrol(&app).await, 404);
}

#[tokio::test]
async fn the_consumer_routes_are_not_mounted_without_the_gateway() {
    let ctx = context(
        crate::common::reference_admitted(&[ExtensionId::new("gateway")])
            .expect("the reference composition admits without the gateway"),
    )
    .await;
    assert!(
        !ctx.kernel().state().confers_row("consumer-catalog"),
        "no consumer catalogue is conferred without the gateway's bridge views"
    );
    let app = serve(&ctx);
    assert_eq!(
        get(&app, "/.well-known/agent-cards").await,
        200,
        "a sibling member's route is served, so the server mounts member route sets"
    );
    assert_eq!(post(&app, ApiPaths::CONSUMER_RECEIPTS).await, 404);
}
