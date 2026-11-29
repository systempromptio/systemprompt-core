//! A remote role's purpose-bound credential reaches only its allowlist.
//!
//! Every path `ApiPaths` declares (each names a route family) is refused to
//! the role unless it lies under an entry of `ROLE_ROUTES`, and the
//! authorization gate itself refuses the role's credential on the API-key
//! route even when its owner is an administrator, while the same owner
//! without the purpose passes.

use axum::Router;
use axum::body::Body;
use axum::routing::post;
use http::{Request, StatusCode};
use systemprompt_api::services::middleware::{ROLE_ROUTES, authz_gate, role_may_reach};
use systemprompt_extension::AuthzPolicy;
use systemprompt_identifiers::ContextId;
use systemprompt_models::auth::UserType;
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::sessions::role_purpose;
use tower::ServiceExt;

use super::gateway_prefixes::api_path_constants;
use crate::common::request_context;

#[test]
fn every_route_family_outside_the_allowlist_refuses_the_role() {
    let constants = api_path_constants();
    assert!(constants.len() > 50, "ApiPaths constants were read");
    for (name, path) in &constants {
        if !path.starts_with('/') {
            continue;
        }
        let allowed = ROLE_ROUTES.iter().any(|route| {
            path == route
                || path
                    .strip_prefix(route)
                    .is_some_and(|rest| rest.starts_with('/'))
        });
        assert_eq!(
            role_may_reach(path),
            allowed,
            "{name} ({path}) is reachable to a remote role only if it is allowlisted"
        );
    }
    for refused in [
        ApiPaths::ADMIN_BASE,
        ApiPaths::BRIDGE_PERSONAL_KEYS,
        ApiPaths::BRIDGE_DEVICE,
        ApiPaths::BRIDGE_NOTIFICATIONS,
        ApiPaths::BRIDGE_DRIVE_TOKEN,
        "/api/v1/admin/api-keys",
        "/api/v1/sessions",
        "/api/v1/approvals",
    ] {
        assert!(!role_may_reach(refused), "{refused} refuses a remote role");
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
