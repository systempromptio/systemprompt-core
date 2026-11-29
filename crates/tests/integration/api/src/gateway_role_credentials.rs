//! A remote role's credential on the real gateway mount (`/v1`, the role
//! gate over every part): a request carrying a role's token in one
//! credential header and anything in another is refused on every route the
//! role does not reach, so no second header carries the role past the gate to
//! a handler that reads a different one. A token exchanged from a role's
//! PAT is bound to the PAT's own gateway session whatever `x-session-id` the
//! role sends, so it dies when the role's purpose is revoked.

use std::time::Duration;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use systemprompt_agent_runs::credentials::{
    IssueRunCredentials, RunCredentialLimits, RunCredentialService,
};
use systemprompt_agent_runs::repository::RunCredentialRepositories;
use systemprompt_api::routes::gateway::gateway_router;
use systemprompt_identifiers::{ContextId, SessionId};
use systemprompt_models::ApiPaths;
use systemprompt_models::sessions::role_purpose;
use systemprompt_runtime::AppContext;
use systemprompt_users::{
    ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, IssueApiKeyParams,
};
use tower::ServiceExt;

use super::common::{edge_view, setup_ctx};

fn mounted(ctx: &AppContext) -> Result<Router> {
    let gateway =
        gateway_router(ctx, ctx.admitted(), ctx.kernel())?.layer(axum::Extension(edge_view(ctx)));
    Ok(Router::new().nest(ApiPaths::GATEWAY_BASE, gateway))
}

async fn send(
    app: &Router,
    method: Method,
    path: &str,
    headers: &[(&str, String)],
) -> Result<(StatusCode, serde_json::Value)> {
    let mut builder = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        builder = builder.header(*name, value);
    }
    let request = builder
        .header("content-type", "application/json")
        .body(Body::from("{}"))?;
    let response = app.clone().oneshot(request).await?;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await?;
    Ok((
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    ))
}

async fn role_key(
    ctx: &AppContext,
    pool: &systemprompt_database::DbPool,
    purpose: &str,
) -> Result<String> {
    let uniq = uuid::Uuid::new_v4();
    let user = systemprompt_identifiers::UserId::new(uniq.to_string());
    systemprompt_test_fixtures::seed_user_row(pool, &user, &format!("role-{uniq}@example.invalid"))
        .await?;
    let issued = ApiKeyService::new(
        systemprompt_test_fixtures::user_repository(ctx),
        ApiKeyLifetime::unbounded(),
    )
    .issue(IssueApiKeyParams {
        user_id: &user,
        name: "remote role",
        expires_at: None,
        limits: &ApiKeyLimits::default(),
        scopes: &[],
        purpose: Some(purpose),
        kind: ApiKeyKind::User,
    })
    .await?;
    Ok(issued.secret)
}

async fn exchanged(app: &Router, pat: &str, headers: &[(&str, String)]) -> Result<String> {
    Ok(exchange(app, pat, headers).await?["token"]
        .as_str()
        .expect("token")
        .to_owned())
}

async fn exchange(
    app: &Router,
    pat: &str,
    headers: &[(&str, String)],
) -> Result<serde_json::Value> {
    let mut presented = vec![("authorization", format!("Bearer {pat}"))];
    presented.extend(headers.iter().cloned());
    let (status, access) = send(app, Method::POST, ApiPaths::BRIDGE_AUTH_PAT, &presented).await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "a role's PAT exchanges on its own route: {access}"
    );
    Ok(access)
}

#[tokio::test]
async fn a_role_token_behind_a_second_credential_header_is_refused() -> Result<()> {
    let (pool, ctx) = setup_ctx().await?;
    let app = mounted(&ctx)?;
    let pat = role_key(&ctx, &pool, &role_purpose(&ContextId::generate())).await?;
    let token = exchanged(&app, &pat, &[]).await?;
    let refused = [
        (Method::POST, ApiPaths::BRIDGE_AUTH_OAUTH_CLIENT),
        (Method::POST, ApiPaths::BRIDGE_DEVICE),
        (Method::POST, ApiPaths::BRIDGE_PROFILE_ENABLED_HOSTS),
    ];
    for (method, route) in refused {
        for decoy in ["x-systemprompt-authorization", "x-api-key"] {
            let headers = [
                (decoy, "not-a-credential".to_owned()),
                ("authorization", format!("Bearer {token}")),
            ];
            let (status, body) = send(&app, method.clone(), route, &headers).await?;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{decoy} beside a role token on {route}: {body}"
            );
        }
        let headers = [
            ("x-systemprompt-authorization", format!("Bearer {token}")),
            ("authorization", "Bearer sk-vendor".to_owned()),
        ];
        let (status, body) = send(&app, method.clone(), route, &headers).await?;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "a role token beside a vendor key on {route}: {body}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_token_exchanged_from_a_role_pat_dies_with_the_roles_session() -> Result<()> {
    let (pool, ctx) = setup_ctx().await?;
    let app = mounted(&ctx)?;
    let uniq = uuid::Uuid::new_v4();
    let owner = systemprompt_identifiers::UserId::new(uniq.to_string());
    systemprompt_test_fixtures::seed_user_row(
        &pool,
        &owner,
        &format!("owner-{uniq}@example.invalid"),
    )
    .await?;
    let issuer = RunCredentialService::new(
        RunCredentialRepositories::new(
            &pool,
            systemprompt_test_fixtures::oauth_fixture_repository(&pool),
        ),
        ApiKeyLifetime::unbounded(),
        systemprompt_test_fixtures::test_token_authority("https://issuer.role-session.test"),
        &systemprompt_test_fixtures::test_config(),
    );
    let purpose = role_purpose(&ContextId::generate());
    let credentials = issuer
        .issue(IssueRunCredentials {
            user_id: owner.clone(),
            name: "remote-session-test".to_owned(),
            ttl: Duration::from_secs(600),
            scopes: Vec::new(),
            plugin_id: None,
            limits: RunCredentialLimits::default(),
            purpose: Some(purpose.clone()),
        })
        .await?;
    let chosen = SessionId::generate();
    let access = exchange(
        &app,
        credentials.pat.as_str(),
        &[("x-session-id", chosen.to_string())],
    )
    .await?;
    assert_eq!(
        access["headers"]["x-session-id"],
        credentials.gateway_session_id.as_str(),
        "the token is bound to the PAT's own session, not the caller's: {access}"
    );
    let token = access["token"].as_str().expect("token").to_owned();
    let whoami = [("authorization", format!("Bearer {token}"))];
    let (status, body) = send(&app, Method::GET, ApiPaths::BRIDGE_WHOAMI, &whoami).await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "the live token reaches whoami: {body}"
    );

    assert_eq!(issuer.revoke_purpose(&purpose).await?, 1);
    let (status, body) = send(&app, Method::GET, ApiPaths::BRIDGE_WHOAMI, &whoami).await?;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a token exchanged before revocation is refused: {body}"
    );
    Ok(())
}
