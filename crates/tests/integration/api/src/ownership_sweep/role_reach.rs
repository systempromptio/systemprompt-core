//! A remote role's purpose-bound credential reaches only its allowlist.
//!
//! The allowlist is pinned entry by entry, so an entry planted beside them
//! fails here. Every path `ApiPaths` declares (each names a route family,
//! its parameters filled with an id) is refused to the role unless it is
//! exactly the template of an entry of `ROLE_ROUTES`, by that entry's method;
//! nothing under an entry is reached by prefix. A document's place admits
//! only a document id, so the literal routes beside `/{document_id}`
//! (`/people`, `/schema`, `/import`, the live-page broker) are refused. The
//! authorization gate itself refuses the role's credential on the API-key
//! route even when its owner is an administrator, while the same owner
//! without the purpose passes. An MCP server's endpoint is reached by the
//! transport's three methods and nothing else under the MCP base is, which
//! the gate itself enforces over a router shaped like the MCP mount: every
//! other path and method under the base is refused to the role and passed for
//! its owner, and an encoded or dot segment in the server's place is one
//! segment, admitted only to the endpoint's shape (the proxy then looks the
//! name up exactly). On the real discovery mounts the role reads
//! `/health` and `/api/v1/health` and is refused `/api/v1/health/detail`,
//! which its owner still reads.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::routing::{any, post};
use http::{Method, Request, StatusCode};
use systemprompt_api::services::middleware::{ROLE_ROUTES, authz_gate, role_may_reach};
use systemprompt_api::services::server::{
    SchedulerHealth, authenticated_discovery_router, discovery_router,
};
use systemprompt_extension::AuthzPolicy;
use systemprompt_identifiers::ContextId;
use systemprompt_models::auth::UserType;
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::sessions::role_purpose;
use tower::ServiceExt;

use super::gateway_prefixes::api_path_constants;
use crate::common::{request_context, setup_ctx};

const ROLE_REFUSAL: &str = "a remote role's credential does not reach this route";

fn filled(template: &str) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    template
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') {
                id.as_str()
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

const PINNED: [(Method, &str); 18] = [
    (Method::GET, ApiPaths::WELLKNOWN_BRIDGE),
    (Method::POST, ApiPaths::PUBLIC_HOOKS_GOVERN),
    (Method::GET, ApiPaths::PUBLIC_HOOKS_DECISIONS),
    (Method::POST, ApiPaths::PUBLIC_HOOKS_TRACK),
    (Method::GET, ApiPaths::HEALTH),
    (Method::GET, ApiPaths::HEALTH_ROOT),
    (Method::POST, ApiPaths::MCP_SERVER_ENDPOINT_ROUTE),
    (Method::GET, ApiPaths::MCP_SERVER_ENDPOINT_ROUTE),
    (Method::DELETE, ApiPaths::MCP_SERVER_ENDPOINT_ROUTE),
    (Method::GET, ApiPaths::DOCUMENTS),
    (Method::GET, ApiPaths::DOCUMENT_ROUTE),
    (Method::GET, ApiPaths::DOCUMENT_READ_ROUTE),
    (Method::POST, ApiPaths::DOCUMENTS),
    (Method::PATCH, ApiPaths::DOCUMENT_ROUTE),
    (Method::DELETE, ApiPaths::DOCUMENT_ROUTE),
    (Method::POST, ApiPaths::DOCUMENT_EDITS_ROUTE),
    (Method::POST, ApiPaths::DOCUMENT_COMMENTS_ROUTE),
    (Method::POST, ApiPaths::DOCUMENT_HELD_WRITE_CHECK),
];

#[test]
fn the_allowlist_is_pinned_entry_by_entry() {
    let listed: Vec<(Method, &str)> = ROLE_ROUTES
        .iter()
        .map(|route| (route.method.clone(), route.path))
        .collect();
    assert_eq!(
        listed,
        PINNED.to_vec(),
        "ROLE_ROUTES is exactly the pinned set"
    );
}

#[test]
fn every_route_family_outside_the_allowlist_refuses_the_role() {
    let constants = api_path_constants();
    assert!(constants.len() > 50, "ApiPaths constants were read");
    for (name, path) in &constants {
        if !path.starts_with('/') {
            continue;
        }
        let presented = filled(path);
        for method in [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ] {
            let allowed = ROLE_ROUTES
                .iter()
                .any(|route| route.path == path.as_str() && route.method == method);
            assert_eq!(
                role_may_reach(&method, &presented),
                allowed,
                "{method} {name} ({path}) is reachable to a remote role only if it is allowlisted"
            );
        }
    }
    for refused in [
        ApiPaths::ADMIN_BASE,
        ApiPaths::BRIDGE_PERSONAL_KEYS,
        ApiPaths::BRIDGE_DEVICE,
        ApiPaths::BRIDGE_NOTIFICATIONS,
        ApiPaths::BRIDGE_DRIVE_TOKEN,
        ApiPaths::HEALTH_DETAIL,
        ApiPaths::PUBLIC_HOOKS,
        "/api/public/hooks/other",
        "/health/detail",
        "/api/v1/admin/api-keys",
        "/api/v1/sessions",
        "/api/v1/approvals",
        ApiPaths::MCP_BASE,
        ApiPaths::MCP_REGISTRY,
        ApiPaths::MCP_SERVER_PREFIX,
        "/api/v1/mcp/executions/0d5c2f6e",
        "/api/v1/mcp/docs",
        "/api/v1/mcp/docs/",
        "/api/v1/mcp/docs/sse",
        "/api/v1/mcp/docs/mcp/",
        "/api/v1/mcp/docs/mcp/.well-known/oauth-protected-resource",
        "/api/v1/mcp/docs/mcp/.well-known/oauth-authorization-server",
        "/api/v1/mcp//mcp",
        "/api/v1/agents/docs/mcp",
        "/api/v1/documents/import",
        "/api/v1/documents/people",
        "/api/v1/documents/schema",
        "/api/v1/documents/subjects",
        "/api/v1/documents/live-pages",
        "/api/v1/documents/live-pages/x/artifact/publish",
        "/api/v1/documents/not-a-document-id",
        "/api/v1/documents/",
        ApiPaths::DOCUMENT_FOLDERS,
        ApiPaths::UPLOADS,
        "/api/v1/uploads/0d5c2f6e-0000-4000-8000-000000000000/complete",
    ] {
        assert!(
            !role_may_reach(&Method::GET, refused) && !role_may_reach(&Method::POST, refused),
            "{refused} refuses a remote role"
        );
    }
}

#[test]
fn a_role_route_is_matched_by_method_and_template() {
    assert!(role_may_reach(&Method::GET, ApiPaths::HEALTH));
    assert!(role_may_reach(&Method::GET, ApiPaths::HEALTH_ROOT));
    assert!(!role_may_reach(&Method::POST, ApiPaths::HEALTH));
    assert!(role_may_reach(&Method::POST, ApiPaths::PUBLIC_HOOKS_GOVERN));
    assert!(!role_may_reach(&Method::GET, ApiPaths::PUBLIC_HOOKS_GOVERN));
    assert!(role_may_reach(
        &Method::GET,
        ApiPaths::PUBLIC_HOOKS_DECISIONS
    ));
    assert!(!role_may_reach(
        &Method::POST,
        ApiPaths::PUBLIC_HOOKS_DECISIONS
    ));
    assert!(!role_may_reach(&Method::GET, "/api/v1/health/"));
    let server = ApiPaths::mcp_server_endpoint("docs");
    for method in [Method::POST, Method::GET, Method::DELETE] {
        assert!(
            role_may_reach(&method, &server),
            "{method} reaches an MCP server's endpoint"
        );
    }
    for method in [Method::PUT, Method::PATCH, Method::OPTIONS, Method::HEAD] {
        assert!(
            !role_may_reach(&method, &server),
            "{method} is not a method of the MCP transport"
        );
    }
    assert!(!role_may_reach(
        &Method::GET,
        "/.well-known/systemprompt-bridge/x"
    ));
}

async fn mcp_call(method: Method, path: &str, purpose: Option<String>) -> StatusCode {
    let mut context = request_context("role-owner").with_user_type(UserType::User);
    if let Some(purpose) = purpose {
        context = context.with_caller_purpose(purpose);
    }
    let app = Router::new()
        .route(ApiPaths::MCP_REGISTRY, any(|| async { StatusCode::OK }))
        .route(
            "/api/v1/mcp/{service_name}/{*path}",
            any(|| async { StatusCode::OK }),
        )
        .route(
            "/api/v1/mcp/{service_name}",
            any(|| async { StatusCode::OK }),
        )
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(axum::middleware::from_fn(|req, next| async move {
            authz_gate(AuthzPolicy::deferred_to_handler(), req, next).await
        }))
        .layer(axum::Extension(context));
    let request = Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .expect("request");
    app.oneshot(request).await.expect("response").status()
}

const MCP_OTHER_PATHS: [&str; 9] = [
    "/api/v1/mcp/registry",
    "/api/v1/mcp/docs",
    "/api/v1/mcp/docs/",
    "/api/v1/mcp/docs/sse",
    "/api/v1/mcp/docs/mcp/",
    "/api/v1/mcp/docs/mcp/messages",
    "/api/v1/mcp/docs/executions",
    "/api/v1/mcp/docs/mcp/.well-known/oauth-protected-resource",
    "/api/v1/mcp/docs/../registry",
];

#[tokio::test]
async fn the_gate_refuses_a_role_every_other_path_and_method_under_the_mcp_base() {
    let purpose = || Some(role_purpose(&ContextId::generate()));
    for path in MCP_OTHER_PATHS {
        for method in [Method::GET, Method::POST, Method::DELETE, Method::PUT] {
            assert_eq!(
                mcp_call(method.clone(), path, purpose()).await,
                StatusCode::FORBIDDEN,
                "{method} {path} refuses a remote role"
            );
            assert_ne!(
                mcp_call(method.clone(), path, None).await,
                StatusCode::FORBIDDEN,
                "{method} {path} is unaffected for its owner"
            );
        }
    }
    let endpoint = ApiPaths::mcp_server_endpoint("docs");
    for method in [Method::PUT, Method::PATCH, Method::OPTIONS] {
        assert_eq!(
            mcp_call(method.clone(), &endpoint, purpose()).await,
            StatusCode::FORBIDDEN,
            "{method} is not a method of the MCP transport"
        );
    }
    for method in [Method::POST, Method::GET, Method::DELETE] {
        assert_eq!(
            mcp_call(method.clone(), &endpoint, purpose()).await,
            StatusCode::OK,
            "{method} reaches the endpoint"
        );
    }
}

#[tokio::test]
async fn an_encoded_or_dot_segment_is_one_server_segment_at_the_gate() {
    let purpose = || Some(role_purpose(&ContextId::generate()));
    for admitted in [
        "/api/v1/mcp/a%2Fb/mcp",
        "/api/v1/mcp/../mcp",
        "/api/v1/mcp/%2E%2E/mcp",
    ] {
        assert_eq!(
            mcp_call(Method::POST, admitted, purpose()).await,
            StatusCode::OK,
            "{admitted} has the endpoint's shape; the proxy looks the name up exactly"
        );
    }
    for refused in [
        "/api/v1/mcp/a/b/mcp",
        "/api/v1/mcp/docs/mcp/%2E%2E",
        "/api/v1/mcp/docs/%2E%2E/mcp/x",
        "/api/v1/mcp//mcp",
    ] {
        assert_eq!(
            mcp_call(Method::POST, refused, purpose()).await,
            StatusCode::FORBIDDEN,
            "{refused} refuses a remote role"
        );
    }
}

async fn issue_key_as(purpose: Option<String>) -> StatusCode {
    let mut context = request_context("role-owner").with_user_type(UserType::Admin);
    if let Some(purpose) = purpose {
        context = context.with_caller_purpose(purpose);
    }
    let app = Router::new()
        .route(
            "/api/v1/admin/api-keys",
            post(|| async { StatusCode::CREATED }),
        )
        .layer(axum::middleware::from_fn(|req, next| async move {
            authz_gate(AuthzPolicy::admin(), req, next).await
        }))
        .layer(axum::Extension(context));
    let request = Request::post("/api/v1/admin/api-keys")
        .body(Body::empty())
        .expect("request");
    app.oneshot(request).await.expect("response").status()
}

#[tokio::test]
async fn the_gate_refuses_a_role_credential_on_the_api_key_route() {
    assert_eq!(issue_key_as(None).await, StatusCode::CREATED);
    let purpose = role_purpose(&ContextId::generate());
    assert_eq!(issue_key_as(Some(purpose)).await, StatusCode::FORBIDDEN);
}

fn gated(router: Router, policy: AuthzPolicy) -> Router {
    router.layer(axum::middleware::from_fn(move |req, next| async move {
        authz_gate(policy, req, next).await
    }))
}

async fn health_call(app: &Router, path: &str, purpose: Option<&str>) -> (StatusCode, String) {
    let mut context = request_context("role-owner").with_user_type(UserType::User);
    if let Some(purpose) = purpose {
        context = context.with_caller_purpose(purpose.to_owned());
    }
    let request = Request::get(path).body(Body::empty()).expect("request");
    let response = app
        .clone()
        .layer(axum::Extension(context))
        .oneshot(request)
        .await
        .expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn the_real_health_mounts_refuse_a_role_the_detail_and_serve_it_health() {
    let (_db, ctx) = setup_ctx().await.expect("context");
    let app = gated(
        discovery_router(&ctx).expect("the discovery mount"),
        AuthzPolicy::public(),
    )
    .merge(gated(
        authenticated_discovery_router(&ctx).expect("the authenticated discovery mount"),
        AuthzPolicy::authenticated(),
    ))
    .layer(axum::Extension(Arc::new(SchedulerHealth::new())));
    let purpose = role_purpose(&ContextId::generate());

    let (status, body) = health_call(&app, ApiPaths::HEALTH_DETAIL, Some(&purpose)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(
        body.contains(ROLE_REFUSAL),
        "refused by the role gate: {body}"
    );

    let (status, body) = health_call(&app, ApiPaths::HEALTH_DETAIL, None).await;
    assert_ne!(
        status,
        StatusCode::FORBIDDEN,
        "the owner reads the detail: {body}"
    );

    for path in [ApiPaths::HEALTH, ApiPaths::HEALTH_ROOT] {
        let (status, body) = health_call(&app, path, Some(&purpose)).await;
        assert!(
            status == StatusCode::OK || status == StatusCode::SERVICE_UNAVAILABLE,
            "a role reads {path}: {status} {body}"
        );
        assert!(!body.contains(ROLE_REFUSAL), "{path}: {body}");
    }
}
