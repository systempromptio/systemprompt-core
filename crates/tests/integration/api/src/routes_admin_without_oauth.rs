//! The scheduler's admin routes without the `oauth` member, on the real router
//! of the reference composition.
//!
//! With `oauth` and every optional member declaring bearer-authenticated
//! routes disabled, the composition boots with the required scheduler, and the
//! admin CLI and the services status and refresh answer `404` to an anonymous
//! caller: their sets are not mounted, so nothing under them is served
//! unauthenticated. With `oauth` composed the same paths are mounted behind
//! the admin gate and refuse an anonymous caller.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt::CompositionError;
use systemprompt_api::services::server::{ReadinessState, setup_api_server};
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::profile::{NodeRole, RateLimitsConfig};
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_app_context_with_extensions, fixture_config,
};
use tower::ServiceExt;

fn admin_routes() -> [(Method, &'static str); 4] {
    [
        (Method::POST, "/api/v1/admin/cli"),
        (Method::GET, "/api/v1/admin/services/status"),
        (Method::POST, "/api/v1/admin/services/refresh"),
        (Method::POST, "/api/v1/admin/services/refresh?restart=true"),
    ]
}

fn without_oauth() -> Result<Vec<ExtensionId>> {
    let mut disabled = vec![ExtensionId::new("oauth")];
    loop {
        let Err(error) = super::common::reference_admitted(&disabled) else {
            return Ok(disabled);
        };
        match error.downcast_ref::<CompositionError>() {
            Some(CompositionError::BearerRoutesWithoutOauth { members }) => {
                let fresh: Vec<ExtensionId> = members
                    .iter()
                    .filter(|member| !disabled.contains(member))
                    .cloned()
                    .collect();
                anyhow::ensure!(
                    !fresh.is_empty(),
                    "the refusal names a new member: {members:?}"
                );
                disabled.extend(fresh);
            },
            Some(
                CompositionError::DisabledDependency { owner, .. }
                | CompositionError::WithheldDependency { owner, .. },
            ) if !disabled.contains(owner) => disabled.push(owner.clone()),
            _ => return Err(error),
        }
    }
}

async fn node(disabled: &[ExtensionId]) -> Result<(Arc<AppContext>, Router)> {
    let bootstrap = ensure_test_bootstrap();
    let mut config = fixture_config(&bootstrap.database_url);
    config.role = NodeRole::All;
    config.rate_limits = RateLimitsConfig::disabled();
    config.trusted_proxies = Vec::new();
    let ctx =
        fixture_app_context_with_extensions(config, super::common::reference_admitted(disabled)?)
            .await?;
    let router = setup_api_server(
        &ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(ReadinessState::new()),
    )
    .map_err(|e| anyhow::anyhow!("setup_api_server failed: {e}"))?;
    Ok((ctx, router))
}

async fn anonymous(app: &Router, method: Method, uri: &str) -> Result<StatusCode> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"args":["status"],"timeout_secs":1}"#))?;
    request
        .extensions_mut()
        .insert(ConnectInfo("127.0.0.1:40100".parse::<SocketAddr>()?));
    Ok(app.clone().oneshot(request).await?.status())
}

#[tokio::test]
async fn without_oauth_the_scheduler_boots_and_its_admin_routes_answer_404() -> Result<()> {
    let disabled = without_oauth()?;
    assert!(
        !disabled.contains(&ExtensionId::new("scheduler")),
        "the required scheduler is never disabled: {disabled:?}"
    );
    let (ctx, app) = node(&disabled).await?;
    assert!(
        ctx.admitted()
            .built()
            .contains(&ExtensionId::new("scheduler"))
    );
    for (method, uri) in admin_routes() {
        assert_eq!(
            anonymous(&app, method.clone(), uri).await?,
            StatusCode::NOT_FOUND,
            "{method} {uri} is not mounted without oauth"
        );
    }
    Ok(())
}

#[tokio::test]
async fn with_oauth_the_admin_routes_are_mounted_behind_the_admin_gate() -> Result<()> {
    let (_ctx, app) = node(&[]).await?;
    for (method, uri) in admin_routes() {
        let status = anonymous(&app, method.clone(), uri).await?;
        assert!(
            matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN),
            "{method} {uri} refuses an anonymous caller: {status}"
        );
    }
    Ok(())
}
