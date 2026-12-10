//! A remote role's credential reaches only its own routes on the gateway.
//!
//! The gateway surface authenticates inside its handlers, outside the
//! authorization gate, so the mount places the role gate over every part of
//! it. Every gateway route, read from the router source as the prefix sweep
//! reads it (the built-in surface and the public session mint), carries a
//! decision here: reachable to a role (`ROLE_GATEWAY_ROUTES`) or refused. A
//! route with no decision fails the sweep. Each route is then called through
//! the gate with a role's token, a role's API key, the owner's own token and
//! key and no credential, each in every credential header, and with two
//! headers at once: the role is refused everywhere but its allowlist whichever
//! header carries it, and nothing else is. The same decision is then read off
//! the real gateway mount (`served_gateway`, every part through the server's
//! own gateway mount) with a token a role's own PAT signed in for: every
//! refused route that is mounted answers with the role gate's refusal, and no
//! allowed one does, so a part left outside the gate fails here, whatever its
//! source says.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::routing::any;
use http::{Method, Request, StatusCode};
use systemprompt_api::services::middleware::{
    ROLE_GATEWAY_ROUTES, RoleGatewayGate, role_gateway_gate, role_may_reach_gateway,
};
use systemprompt_extension::router::GatewayKeyPurposes;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::auth::API_KEY_PREFIX;
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::sessions::role_purpose;
use systemprompt_test_fixtures::{
    FIXTURE_JWT_ISSUER, fixture_request_authenticator, mint_bridge_jwt_for,
};
use systemprompt_traits::BoxedSource;
use tower::ServiceExt;

use super::gateway_prefixes::{
    PUBLIC_SESSIONS_SITE, api_path_constants, on_builtin_surface, resolve, route_paths,
};
use super::inventory::sources;
use crate::common::{edge_view, setup_ctx};

fn gateway_paths() -> BTreeSet<String> {
    let constants = api_path_constants();
    route_paths(&sources())
        .into_iter()
        .filter_map(|(site, arg)| {
            let base = if site == PUBLIC_SESSIONS_SITE {
                ApiPaths::GATEWAY_PUBLIC_BASE
            } else if on_builtin_surface(&site) {
                ApiPaths::GATEWAY_BASE
            } else {
                return None;
            };
            let path = resolve(&site, &arg, &constants);
            Some(if path == "/" {
                base.to_owned()
            } else {
                format!("{base}{path}")
            })
        })
        .collect()
}

fn v1(path: &str) -> String {
    format!("{}{path}", ApiPaths::GATEWAY_BASE)
}

fn refused() -> BTreeSet<String> {
    [
        ApiPaths::GATEWAY_BASE.to_owned(),
        v1("/responses"),
        v1(ApiPaths::OTEL),
        v1(ApiPaths::OTEL_REST_ROUTE),
        v1("/me/provider-credentials"),
        v1("/me/provider-credentials/{credential}"),
        ApiPaths::BRIDGE_DEVICE.to_owned(),
        ApiPaths::BRIDGE_PROFILE_ENABLED_HOSTS.to_owned(),
        ApiPaths::BRIDGE_PROFILE_HOST_MODEL_FILTER.to_owned(),
        ApiPaths::BRIDGE_PROFILE_USAGE.to_owned(),
        ApiPaths::BRIDGE_HEARTBEAT.to_owned(),
        ApiPaths::BRIDGE_STREAM.to_owned(),
        ApiPaths::BRIDGE_LATEST.to_owned(),
        ApiPaths::BRIDGE_DOWNLOAD_ROUTE.to_owned(),
        ApiPaths::HARNESS_LATEST.to_owned(),
        ApiPaths::HARNESS_DOWNLOAD_ROUTE.to_owned(),
        ApiPaths::BRIDGE_AUTH_SESSION.to_owned(),
        ApiPaths::BRIDGE_AUTH_SESSION_PAT.to_owned(),
        ApiPaths::BRIDGE_AUTH_OAUTH_CLIENT.to_owned(),
        ApiPaths::BRIDGE_DRIVE_MANIFEST.to_owned(),
        ApiPaths::BRIDGE_DRIVE_CHANGES.to_owned(),
        ApiPaths::BRIDGE_DRIVE_BLOB_ROUTE.to_owned(),
        ApiPaths::BRIDGE_DRIVE_COMMIT.to_owned(),
        ApiPaths::BRIDGE_DRIVE_TRASH.to_owned(),
        ApiPaths::BRIDGE_DRIVE_MOVE.to_owned(),
        ApiPaths::BRIDGE_DRIVE_PRESENCE.to_owned(),
        ApiPaths::BRIDGE_DRIVE_TOKEN.to_owned(),
        ApiPaths::BRIDGE_DRIVE_PROPOSALS.to_owned(),
        format!("{}/sessions", ApiPaths::GATEWAY_PUBLIC_BASE),
    ]
    .into_iter()
    .collect()
}

#[test]
fn every_gateway_route_carries_a_role_decision() {
    let found = gateway_paths();
    assert!(found.len() > 30, "the gateway surface was read: {found:?}");
    let allowed: BTreeSet<String> = ROLE_GATEWAY_ROUTES
        .iter()
        .map(|route| route.path.to_owned())
        .collect();
    let refused = refused();
    assert!(
        allowed.is_disjoint(&refused),
        "a route is both allowed and refused"
    );
    let decided: BTreeSet<String> = allowed.union(&refused).cloned().collect();
    let undecided: Vec<&String> = found.difference(&decided).collect();
    assert!(
        undecided.is_empty(),
        "gateway routes with no remote-role decision (add each to ROLE_GATEWAY_ROUTES or \
         to the refused list here): {undecided:#?}"
    );
    let stale: Vec<&String> = decided.difference(&found).collect();
    assert!(
        stale.is_empty(),
        "decisions for routes that no longer exist: {stale:#?}"
    );
    for path in &found {
        assert_eq!(
            ROLE_GATEWAY_ROUTES
                .iter()
                .any(|route| role_may_reach_gateway(&route.method, path)),
            allowed.contains(path),
            "{path}"
        );
    }
}

#[test]
fn a_role_route_is_matched_by_method_and_template() {
    let file = concrete(ApiPaths::BRIDGE_PLUGIN_FILE_ROUTE);
    assert!(role_may_reach_gateway(&Method::GET, &file));
    assert!(!role_may_reach_gateway(&Method::POST, &file));
    assert!(!role_may_reach_gateway(
        &Method::GET,
        "/v1/bridge/plugins/x"
    ));
    assert!(!role_may_reach_gateway(
        &Method::GET,
        "/v1/bridge/plugins//a"
    ));
    assert!(role_may_reach_gateway(
        &Method::GET,
        ApiPaths::BRIDGE_PROFILE
    ));
    assert!(!role_may_reach_gateway(
        &Method::POST,
        ApiPaths::BRIDGE_PROFILE
    ));
    assert!(!role_may_reach_gateway(
        &Method::GET,
        ApiPaths::GATEWAY_MESSAGES
    ));
    assert!(!role_may_reach_gateway(
        &Method::GET,
        "/v1/bridge/profile/usage"
    ));
}

fn method_for(path: &str) -> Option<Method> {
    ROLE_GATEWAY_ROUTES
        .iter()
        .find(|route| route.path == path)
        .map(|route| route.method.clone())
}

#[derive(Debug)]
struct RoleKeys {
    role: String,
}

#[async_trait]
impl GatewayKeyPurposes for RoleKeys {
    async fn purpose_of(&self, presented: &str) -> Result<Option<String>, BoxedSource> {
        Ok(presented.ends_with("role").then(|| self.role.clone()))
    }

    async fn account_of(&self, _presented: &str) -> Result<Option<UserId>, BoxedSource> {
        Ok(None)
    }
}

fn concrete(path: &str) -> String {
    path.split('/')
        .map(|segment| match segment {
            s if s.starts_with("{*") => "a/b",
            s if s.starts_with('{') => "x",
            s => s,
        })
        .collect::<Vec<_>>()
        .join("/")
}

const FORMS: [&str; 3] = ["x-systemprompt-authorization", "authorization", "x-api-key"];

async fn status(
    app: &Router,
    method: &Method,
    path: &str,
    credentials: &[(&str, &str)],
) -> StatusCode {
    let mut request = Request::builder()
        .method(method.clone())
        .uri(concrete(path));
    for (name, credential) in credentials {
        request = request.header(*name, format!("Bearer {credential}"));
    }
    app.clone()
        .oneshot(request.body(Body::empty()).expect("request"))
        .await
        .expect("response")
        .status()
}

#[tokio::test]
async fn the_gate_refuses_a_role_everywhere_but_its_allowlist() {
    let (db, _ctx) = setup_ctx().await.expect("context");
    let purpose = role_purpose(&ContextId::generate());
    let gate = RoleGatewayGate {
        authenticator: fixture_request_authenticator(&db),
        key_purposes: Some(Arc::new(RoleKeys {
            role: purpose.clone(),
        })),
    };
    let paths = gateway_paths();
    let router = paths.iter().fold(Router::new(), |router, path| {
        router.route(path, any(|| async { StatusCode::OK }))
    });
    let app = role_gateway_gate(router, &gate);
    let owner = UserId::new("role-owner");
    let role_token = mint_bridge_jwt_for(
        &owner,
        "owner@test.local",
        FIXTURE_JWT_ISSUER,
        Some(purpose),
    );
    let own_token = mint_bridge_jwt_for(&owner, "owner@test.local", FIXTURE_JWT_ISSUER, None);
    let role_key = format!("{API_KEY_PREFIX}role");
    let own_key = format!("{API_KEY_PREFIX}owner");
    let roles = [role_token.as_str(), role_key.as_str()];
    let owners = [own_token.as_str(), own_key.as_str()];
    for path in &paths {
        let allowed = method_for(path);
        let method = allowed.clone().unwrap_or(Method::POST);
        let expected = if allowed.is_some() {
            StatusCode::OK
        } else {
            StatusCode::FORBIDDEN
        };
        if let Some(allowed) = &allowed {
            let other = if *allowed == Method::GET {
                Method::POST
            } else {
                Method::GET
            };
            for role in [role_token.as_str(), role_key.as_str()] {
                assert_eq!(
                    status(&app, &other, path, &[("authorization", role)]).await,
                    StatusCode::FORBIDDEN,
                    "a role on {path} by {other}, not {allowed}"
                );
            }
        }
        for form in FORMS {
            for role in roles {
                assert_eq!(
                    status(&app, &method, path, &[(form, role)]).await,
                    expected,
                    "role credential in {form} {path}"
                );
            }
            for owner in owners {
                assert_eq!(
                    status(&app, &method, path, &[(form, owner)]).await,
                    StatusCode::OK,
                    "owner credential in {form} {path}"
                );
            }
        }
        for (first, second) in [
            (FORMS[0], FORMS[1]),
            (FORMS[1], FORMS[2]),
            (FORMS[0], FORMS[2]),
        ] {
            for role in roles {
                assert_eq!(
                    status(
                        &app,
                        &method,
                        path,
                        &[(first, "not-a-credential"), (second, role)]
                    )
                    .await,
                    expected,
                    "a role credential behind {first} in {second} {path}"
                );
                assert_eq!(
                    status(
                        &app,
                        &method,
                        path,
                        &[(first, role), (second, own_token.as_str())]
                    )
                    .await,
                    expected,
                    "a role credential in {first} beside the owner's in {second} {path}"
                );
            }
            assert_eq!(
                status(
                    &app,
                    &method,
                    path,
                    &[(first, own_token.as_str()), (second, "sk-vendor")]
                )
                .await,
                StatusCode::OK,
                "the owner's credential beside a vendor key {path}"
            );
        }
        assert_eq!(
            status(&app, &method, path, &[]).await,
            StatusCode::OK,
            "no credential {path}"
        );
    }
}

const ROLE_REFUSAL: &str = "a remote role's credential does not reach this route";

async fn role_signed_in(ctx: &systemprompt_runtime::AppContext, app: &Router) -> String {
    let pool = systemprompt_test_fixtures::test_db_pool().await;
    let user = UserId::new(uuid::Uuid::new_v4().to_string());
    systemprompt_test_fixtures::seed_user_row(
        &pool,
        &user,
        &format!("{}@role-mount.invalid", user.as_str()),
    )
    .await
    .expect("seed the owner");
    let pat = systemprompt_users::ApiKeyService::new(
        systemprompt_test_fixtures::user_repository(ctx),
        systemprompt_users::ApiKeyLifetime::unbounded(),
    )
    .issue(systemprompt_users::IssueApiKeyParams {
        user_id: &user,
        name: "remote role",
        expires_at: None,
        limits: &systemprompt_users::ApiKeyLimits::default(),
        scopes: &[],
        purpose: Some(&role_purpose(&ContextId::generate())),
        kind: systemprompt_users::ApiKeyKind::User,
    })
    .await
    .expect("issue the role's PAT")
    .secret;
    let (status, body) = mounted_call(app, &Method::POST, ApiPaths::BRIDGE_AUTH_PAT, &pat).await;
    assert_eq!(status, StatusCode::OK, "the role signs in: {body}");
    serde_json::from_str::<serde_json::Value>(&body).expect("sign-in reply")["token"]
        .as_str()
        .expect("token")
        .to_owned()
}

async fn mounted_call(
    app: &Router,
    method: &Method,
    path: &str,
    credential: &str,
) -> (StatusCode, String) {
    let request = Request::builder()
        .method(method.clone())
        .uri(concrete(path))
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn the_real_gateway_mount_refuses_a_role_on_every_refused_route() {
    let (_db, ctx) = setup_ctx().await.expect("context");
    let gateway = crate::served_gateway::served_gateway(&ctx)
        .expect("the gateway mount")
        .layer(axum::Extension(edge_view(&ctx)));
    let app = Router::new().nest(ApiPaths::GATEWAY_BASE, gateway);
    let role = role_signed_in(&ctx, &app).await;
    let mut gated = 0;
    for path in refused() {
        if !path.starts_with(ApiPaths::GATEWAY_BASE) {
            continue;
        }
        for method in [Method::GET, Method::POST] {
            let (status, body) = mounted_call(&app, &method, &path, &role).await;
            if status == StatusCode::NOT_FOUND && !body.contains(ROLE_REFUSAL) {
                continue;
            }
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "a role reached {method} {path} on the real mount: {body}"
            );
            assert!(
                body.contains(ROLE_REFUSAL),
                "{method} {path} was refused, but not by the role gate: {body}"
            );
            gated += 1;
        }
    }
    assert!(
        gated >= 20,
        "the real mount answered {gated} refused routes; the sweep did not reach the gateway"
    );
    for route in &ROLE_GATEWAY_ROUTES {
        let (_, body) = mounted_call(&app, &route.method, route.path, &role).await;
        assert!(
            !body.contains(ROLE_REFUSAL),
            "the role gate refused the allowed {} {}: {body}",
            route.method,
            route.path
        );
    }
}

#[test]
fn every_part_of_the_gateway_mount_leaves_behind_the_role_gate() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../entry/api/src/services/server/routes/gateway.rs"),
    )
    .expect("read the gateway mount");
    for part in [
        "for group in admitted_gateway_routes(",
        "gated(group.router)",
    ] {
        assert!(source.contains(part), "the gateway mount builds `{part}`");
    }
    assert_eq!(
        source.matches(".merge(").count(),
        1,
        "the gateway mount merges only the gated admitted groups"
    );
    assert!(
        systemprompt_gateway_entry::http::sets::public_session_routes()
            .layers()
            .contains(&systemprompt_extension::ProtectionLayer::GatewayRoleGate),
        "the public session mint selects the gateway role gate"
    );
}
