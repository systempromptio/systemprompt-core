use axum::Extension;
use axum::http::header::{CACHE_CONTROL, VARY};
use systemprompt_agent_entry::http::registry_routes;
use systemprompt_models::auth::UserType;
use systemprompt_test_fixtures::{ensure_messaging_bootstrap, test_app_context_on};
use tower::ServiceExt;

use super::common::{body_to_string, empty_get, request_context};

async fn registry_as(user_type: UserType) -> anyhow::Result<axum::response::Response> {
    let boot = ensure_messaging_bootstrap();
    let ctx = test_app_context_on(&boot).await;
    let app = crate::common::mounted_set(&ctx, registry_routes()).layer(Extension(
        request_context("registry_reader").with_user_type(user_type),
    ));
    Ok(app.oneshot(empty_get("/")).await?)
}

#[tokio::test]
async fn an_unknown_caller_gets_the_public_card_view() -> anyhow::Result<()> {
    let (status, body) = body_to_string(registry_as(UserType::Unknown).await?).await?;
    assert_eq!(status.as_u16(), 200, "{body}");
    let listing: serde_json::Value = serde_json::from_str(&body)?;
    let cards = listing["data"].as_array().cloned().unwrap_or_default();
    assert!(!cards.is_empty(), "{listing}");
    for card in &cards {
        let uris: Vec<&str> = card["capabilities"]["extensions"]
            .as_array()
            .map(|exts| exts.iter().filter_map(|e| e["uri"].as_str()).collect())
            .unwrap_or_default();
        assert_eq!(uris, ["systemprompt:agent-identity"], "{card}");
    }
    Ok(())
}

#[tokio::test]
async fn the_registry_response_is_private_and_varies_by_credential() -> anyhow::Result<()> {
    for user_type in [UserType::Anon, UserType::User] {
        let response = registry_as(user_type).await?;
        assert_eq!(response.headers()[CACHE_CONTROL], "private, no-store");
        assert_eq!(response.headers()[VARY], "Authorization, Cookie");
    }
    Ok(())
}
