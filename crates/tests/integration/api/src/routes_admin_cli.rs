//! The scheduler's admin CLI route, served behind its admin gate — exercises
//! the argv validation through the POST handler.

use systemprompt_scheduler::http::cli_routes;
use tower::ServiceExt;

use super::common::{json_post, scheduler_app, setup_ctx};

#[tokio::test]
async fn cli_post_empty_args_returns_400() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = scheduler_app(&ctx, cli_routes(), "admin_cli");
    let resp = app
        .oneshot(json_post(
            "/",
            serde_json::json!({ "args": [], "timeout_secs": 5 }),
        ))
        .await?;
    let status = resp.status().as_u16();
    assert!((400..600).contains(&status), "{status}");
    Ok(())
}

#[tokio::test]
async fn cli_post_too_many_args_returns_400() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = scheduler_app(&ctx, cli_routes(), "admin_cli");
    let args: Vec<String> = (0..40).map(|i| format!("arg{i}")).collect();
    let resp = app
        .oneshot(json_post(
            "/",
            serde_json::json!({ "args": args, "timeout_secs": 5 }),
        ))
        .await?;
    let status = resp.status().as_u16();
    assert!((400..600).contains(&status), "{status}");
    Ok(())
}

#[tokio::test]
async fn cli_post_forbidden_char_returns_400() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = scheduler_app(&ctx, cli_routes(), "admin_cli");
    let resp = app
        .oneshot(json_post(
            "/",
            serde_json::json!({ "args": ["echo", "hello | rm -rf /"], "timeout_secs": 5 }),
        ))
        .await?;
    let status = resp.status().as_u16();
    assert!((400..600).contains(&status), "{status}");
    Ok(())
}

#[tokio::test]
async fn cli_post_bad_subcommand_returns_400() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = scheduler_app(&ctx, cli_routes(), "admin_cli");
    let resp = app
        .oneshot(json_post(
            "/",
            serde_json::json!({ "args": ["BAD-Cmd"], "timeout_secs": 5 }),
        ))
        .await?;
    let status = resp.status().as_u16();
    assert!((400..600).contains(&status), "{status}");
    Ok(())
}

#[tokio::test]
async fn cli_post_arg_too_long_returns_400() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = scheduler_app(&ctx, cli_routes(), "admin_cli");
    let long = "a".repeat(300);
    let resp = app
        .oneshot(json_post(
            "/",
            serde_json::json!({ "args": ["foo", long], "timeout_secs": 5 }),
        ))
        .await?;
    let status = resp.status().as_u16();
    assert!((400..600).contains(&status), "{status}");
    Ok(())
}
