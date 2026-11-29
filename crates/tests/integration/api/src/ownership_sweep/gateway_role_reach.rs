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
//! header carries it, and nothing else is.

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

use super::gateway_prefixes::{api_path_constants, on_builtin_surface, resolve, route_paths};
use super::inventory::sources;
use crate::common::setup_ctx;

const PUBLIC_SESSIONS_SITE: &str = "gateway/http/sessions.rs";

fn gateway_paths() -> BTreeSet<String> {
    let constants = api_path_constants();
    route_paths(&sources())
        .into_iter()
        .filter_map(|(site, arg)| {
            let base = if site.starts_with(PUBLIC_SESSIONS_SITE) {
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

#[test]
fn every_part_of_the_gateway_mount_leaves_behind_the_role_gate() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../entry/api/src/routes/gateway/mod.rs"),
    )
    .expect("read the gateway mount");
    for part in [
        "traffic: confined(gated(traffic))",
        "bridge_auth: confined(gated(bridge_auth))",
        "bridge_release: confined(gated(routes.bridge_release))",
        "public_sessions: gated(routes.public_sessions)",
        "router: gated(group.router)",
    ] {
        assert!(source.contains(part), "the gateway mount builds `{part}`");
    }
}
