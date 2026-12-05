//! A refresh of a person's UI session that descends from a device link must
//! present the device key the link issued, over the real router: the refresh
//! token alone is refused, so is one presented with another device's key or
//! with a string that is no key, and none of these refusals consumes the token
//! or ends the family, so the device that holds both still renews. Each
//! refusal answers what an unknown refresh token answers.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::Value;
use systemprompt_models::bridge::gateway::UI_REFRESH_DEVICE_PAT;
use systemprompt_test_fixtures::pkce_pair;

use super::routes_oauth_device_link::{linked, redeem_ui_code, text_of};
use super::routes_oauth_person_ui::{Person, person, refresh, send};

pub(super) async fn refresh_holding(
    p: &Person,
    token: &str,
    pat: &str,
) -> anyhow::Result<(StatusCode, Value)> {
    let form = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", token),
            ("client_id", p.client.client_id.as_str()),
            ("client_secret", p.client.client_secret.as_str()),
            (UI_REFRESH_DEVICE_PAT, pat),
        ])
        .finish();
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/core/oauth/token")
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form))?;
    let (status, text) = send(&p.app, request).await?;
    let body = text
        .split_once('\n')
        .map_or(text.as_str(), |(_, body)| body);
    Ok((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}

struct Linked {
    pat: String,
    refresh: String,
}

async fn signed_in(p: &Person) -> anyhow::Result<Linked> {
    let pair = pkce_pair();
    let link = linked(p, &pair).await?;
    let (status, tokens) = redeem_ui_code(p, text_of(&link, "ui_code"), &pair.verifier).await?;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    Ok(Linked {
        pat: text_of(&link, "pat").to_owned(),
        refresh: text_of(&tokens, "refresh_token").to_owned(),
    })
}

#[tokio::test]
async fn a_refresh_token_alone_is_refused_and_the_family_stands() -> anyhow::Result<()> {
    let p = person(true).await?;
    let device = signed_in(&p).await?;

    let (status, refused) = refresh(&p, &device.refresh).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(refused["access_token"].is_null(), "{refused}");

    let (status, renewed) = refresh_holding(&p, &device.refresh, &device.pat).await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "the refused refresh consumed nothing: {renewed}"
    );
    Ok(())
}

#[tokio::test]
async fn another_devices_key_does_not_renew_this_devices_session() -> anyhow::Result<()> {
    let p = person(true).await?;
    let phone_a = signed_in(&p).await?;
    let phone_b = signed_in(&p).await?;
    assert_ne!(phone_a.pat, phone_b.pat);

    let (status, refused) = refresh_holding(&p, &phone_a.refresh, &phone_b.pat).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(refused["access_token"].is_null(), "{refused}");

    let (status, renewed) = refresh_holding(&p, &phone_a.refresh, &phone_a.pat).await?;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    let (status, renewed) = refresh_holding(&p, &phone_b.refresh, &phone_b.pat).await?;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    Ok(())
}

#[tokio::test]
async fn a_string_that_is_no_key_is_refused() -> anyhow::Result<()> {
    let p = person(true).await?;
    let device = signed_in(&p).await?;
    for presented in ["", "sp_not-a-key", "garbage"] {
        let (status, refused) = refresh_holding(&p, &device.refresh, presented).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{presented:?}: {refused}");
    }
    let (status, renewed) = refresh_holding(&p, &device.refresh, &device.pat).await?;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    Ok(())
}

#[tokio::test]
async fn a_refusal_for_the_missing_key_reads_as_an_unknown_token() -> anyhow::Result<()> {
    let p = person(true).await?;
    let device = signed_in(&p).await?;

    let (unknown_status, unknown) = refresh_holding(&p, "rt-unknown", &device.pat).await?;
    let (alone_status, alone) = refresh(&p, &device.refresh).await?;
    let (wrong_status, wrong) = refresh_holding(&p, &device.refresh, "sp_not-a-key").await?;

    for (status, refused) in [(alone_status, &alone), (wrong_status, &wrong)] {
        assert_eq!(status, unknown_status, "{refused}");
        assert_eq!(refused["error"], unknown["error"], "{refused}");
        assert_eq!(
            refused["error_description"], unknown["error_description"],
            "{refused}"
        );
    }
    Ok(())
}
