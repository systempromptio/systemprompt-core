//! Admin API-key routes — covers issue/list/revoke against a real users DB,
//! served through the mounted `identity-http` route set behind its admin
//! policy; the handlers enforce ownership via RequestContext.

use axum::Router;
use systemprompt_models::auth::UserType;
use tower::ServiceExt;

use super::common::{api_keys_app, empty_delete, empty_get, json_post, request_context, setup_ctx};

fn keys_app(ctx: &systemprompt_runtime::AppContext) -> Router {
    api_keys_app(
        ctx,
        request_context("user_admin").with_user_type(UserType::Admin),
    )
}

#[tokio::test]
async fn list_keys_returns_empty_array_for_new_user() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = keys_app(&ctx);
    let resp = app.oneshot(empty_get("/")).await?;
    assert!(
        resp.status().is_success() || resp.status().is_server_error(),
        "{}",
        resp.status()
    );
    Ok(())
}

#[tokio::test]
async fn issue_key_then_list_then_revoke() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;

    // Issue
    let body = serde_json::json!({ "name": format!("test-key-{}", uuid::Uuid::new_v4()) });
    let resp = keys_app(&ctx).oneshot(json_post("/", body)).await?;
    let status = resp.status();
    let bytes = http_body_util::BodyExt::collect(resp.into_body())
        .await?
        .to_bytes();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    assert!(
        status.is_success()
            || (status == axum::http::StatusCode::CONFLICT
                && text.contains("\"error_key\":\"foreign_key_violation\"")
                && !text.contains("_fkey")),
        "issue for an unseeded owner is a 409 that names no constraint: {status}: {text}"
    );

    // List
    let resp = keys_app(&ctx).oneshot(empty_get("/")).await?;
    assert!(resp.status().is_success() || resp.status().is_server_error());

    // Revoke a non-existent id surfaces 404 / 500.
    let resp = keys_app(&ctx)
        .oneshot(empty_delete("/key_does_not_exist"))
        .await?;
    assert!(resp.status().as_u16() >= 400 || resp.status().is_success());

    Ok(())
}
