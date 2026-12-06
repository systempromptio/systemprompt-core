//! A purpose-bound credential is not exchangeable for an unbound one.
//!
//! A remote role signs in with its own PAT on the real gateway mount and
//! gets a bridge JWT bound to its purpose (`remote-session:<context id>`).
//! Presented in a form body as the `subject_token` of an RFC 8693 exchange at
//! the token endpoint, with a public or a confidential client, it is refused
//! `invalid_grant`: an exchange would mint a token with no purpose and a
//! session of its own, outside both role gates and every revocation of the
//! purpose. The public client here is registered for the authorization code
//! grant alone, as a client a tool registers for itself is. A token bound to
//! any purpose provisions no bridge OAuth client
//! either, since that client's secret would mint the same unbound tokens.

use std::sync::Arc;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt_api::routes::gateway::gateway_router;
use systemprompt_identifiers::{ClientId, ContextId, UserId};
use systemprompt_identity_entry::http::oauth::public_router;
use systemprompt_models::ApiPaths;
use systemprompt_models::sessions::role_purpose;
use systemprompt_oauth::OAuthState;
use systemprompt_oauth::repository::{ClientRepository, CreateClientParams};
use systemprompt_runtime::AppContext;
use systemprompt_traits::AppContext as _;
use systemprompt_users::{
    ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, IssueApiKeyParams,
};
use tower::ServiceExt;

use super::common::{edge_view, identity_view, read_json, setup_ctx};

const TOKEN_EXCHANGE_GRANT: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
const ACCESS_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:access_token";

fn gateway(ctx: &AppContext) -> Result<Router> {
    let gateway =
        gateway_router(ctx, ctx.admitted(), ctx.kernel())?.layer(axum::Extension(edge_view(ctx)));
    Ok(Router::new().nest(ApiPaths::GATEWAY_BASE, gateway))
}

fn token_endpoint(ctx: &Arc<AppContext>) -> Router {
    let state = OAuthState::new(
        systemprompt_test_fixtures::oauth_repositories(ctx)
            .oauth
            .clone(),
        ctx.analytics_provider(),
        ctx.session_provider().expect("sessions"),
        ctx.user_provider().expect("users"),
        systemprompt_test_fixtures::test_oauth_signing(),
    );
    public_router()
        .with_state(
            systemprompt_identity_entry::http::oauth::OAuthRouteState::new(
                state,
                identity_view(ctx),
            ),
        )
        .layer(axum::Extension(edge_view(ctx)))
}

async fn owner(pool: &systemprompt_database::DbPool) -> Result<UserId> {
    let user = UserId::new(uuid::Uuid::new_v4().to_string());
    systemprompt_test_fixtures::seed_user_row_with_roles(
        pool,
        &user,
        &format!("{}@purpose-exchange.invalid", user.as_str()),
        &["user".to_owned()],
    )
    .await?;
    Ok(user)
}

async fn purpose_key(ctx: &AppContext, user: &UserId, purpose: &str) -> Result<String> {
    let issued = ApiKeyService::new(
        systemprompt_test_fixtures::user_repository(ctx),
        ApiKeyLifetime::unbounded(),
    )
    .issue(IssueApiKeyParams {
        user_id: user,
        name: "purpose-bound",
        expires_at: None,
        limits: &ApiKeyLimits::default(),
        scopes: &[],
        purpose: Some(purpose),
        kind: ApiKeyKind::User,
    })
    .await?;
    Ok(issued.secret)
}

async fn call(app: &Router, request: Request<Body>) -> Result<(StatusCode, serde_json::Value)> {
    let response = app.clone().oneshot(request).await?;
    let status = response.status();
    Ok((status, read_json(response).await?))
}

async fn bridge_jwt(app: &Router, pat: &str) -> Result<String> {
    let request = Request::builder()
        .method(Method::POST)
        .uri(ApiPaths::BRIDGE_AUTH_PAT)
        .header(header::AUTHORIZATION, format!("Bearer {pat}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))?;
    let (status, body) = call(app, request).await?;
    assert_eq!(status, StatusCode::OK, "the PAT signs in: {body}");
    Ok(body["token"].as_str().expect("token").to_owned())
}

async fn public_client(pool: &systemprompt_database::DbPool, owner: &UserId) -> Result<ClientId> {
    let client_id = ClientId::new(format!("public-{}", uuid::Uuid::new_v4().simple()));
    ClientRepository::new(pool)
        .create(CreateClientParams {
            client_id: client_id.clone(),
            owner_user_id: owner.clone(),
            client_secret_hash: None,
            registration_token_hash: None,
            client_name: "public test client".to_owned(),
            redirect_uris: vec![systemprompt_test_fixtures::TEST_REDIRECT_URI.to_owned()],
            grant_types: Some(vec!["authorization_code".to_owned()]),
            response_types: Some(vec!["code".to_owned()]),
            scopes: vec!["user".to_owned()],
            token_endpoint_auth_method: Some("none".to_owned()),
            application_type: "native".to_owned(),
            client_uri: None,
            logo_uri: None,
            contacts: None,
        })
        .await
        .map_err(|e| anyhow::anyhow!("create public client: {e}"))?;
    Ok(client_id)
}

fn exchange(subject: &str, client_id: &ClientId, secret: Option<&str>) -> Result<Request<Body>> {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.append_pair("grant_type", TOKEN_EXCHANGE_GRANT)
        .append_pair("subject_token", subject)
        .append_pair("subject_token_type", ACCESS_TOKEN_TYPE)
        .append_pair("client_id", client_id.as_str());
    if let Some(secret) = secret {
        form.append_pair("client_secret", secret);
    }
    Ok(Request::builder()
        .method(Method::POST)
        .uri("/token")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form.finish()))?)
}

fn assert_refused(status: StatusCode, body: &serde_json::Value, client: &str) {
    assert!(
        body["access_token"].is_null(),
        "a role's token exchanged through a {client} client for {body}"
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{client} client: {body}");
    assert_eq!(body["error"], "invalid_grant", "{client} client: {body}");
}

#[tokio::test]
async fn a_role_token_in_a_form_body_is_not_exchanged_through_a_public_client() -> Result<()> {
    let (pool, ctx) = setup_ctx().await?;
    let owner = owner(&pool).await?;
    let pat = purpose_key(&ctx, &owner, &role_purpose(&ContextId::generate())).await?;
    let role_jwt = bridge_jwt(&gateway(&ctx)?, &pat).await?;
    let client = public_client(&pool, &owner).await?;
    let (status, body) = call(&token_endpoint(&ctx), exchange(&role_jwt, &client, None)?).await?;
    assert_refused(status, &body, "public");
    Ok(())
}

#[tokio::test]
async fn a_role_token_is_not_exchanged_through_a_confidential_client() -> Result<()> {
    let (pool, ctx) = setup_ctx().await?;
    let owner = owner(&pool).await?;
    let pat = purpose_key(&ctx, &owner, &role_purpose(&ContextId::generate())).await?;
    let role_jwt = bridge_jwt(&gateway(&ctx)?, &pat).await?;
    let client = systemprompt_test_fixtures::seed_oauth_client(&pool, &owner).await?;
    let (status, body) = call(
        &token_endpoint(&ctx),
        exchange(&role_jwt, &client.client_id, Some(&client.client_secret))?,
    )
    .await?;
    assert_refused(status, &body, "confidential");
    Ok(())
}

#[tokio::test]
async fn a_purpose_bound_token_provisions_no_bridge_oauth_client() -> Result<()> {
    let (pool, ctx) = setup_ctx().await?;
    let owner = owner(&pool).await?;
    let app = gateway(&ctx)?;
    let pat = purpose_key(&ctx, &owner, "farm:purpose-exchange-test").await?;
    let bound = bridge_jwt(&app, &pat).await?;
    let request = Request::builder()
        .method(Method::POST)
        .uri(ApiPaths::BRIDGE_AUTH_OAUTH_CLIENT)
        .header(header::AUTHORIZATION, format!("Bearer {bound}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))?;
    let (status, body) = call(&app, request).await?;
    assert!(
        body["client_secret"].is_null(),
        "a purpose-bound token was given a client secret: {body}"
    );
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    Ok(())
}
