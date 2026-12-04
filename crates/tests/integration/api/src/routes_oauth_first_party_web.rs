//! A first-party web client is a person: the code + PKCE grant of a client the
//! operator declared `kind: first_party_web` mints a browser session over the
//! real router, the same grant for an ordinary client does not, and an
//! undeclared row is never honoured whatever its column says.

use axum::http::StatusCode;
use serde_json::Value;

use super::routes_oauth_person_ui::{Person, claims, person, sign_in};

async fn mark(p: &Person, declared: bool) -> anyhow::Result<()> {
    let source = declared.then_some("identity/console.yaml");
    sqlx::query(
        "UPDATE oauth_clients SET first_party_web = true, declared_source = $2 \
         WHERE client_id = $1",
    )
    .bind(p.client.client_id.as_str())
    .bind(source)
    .execute(p.pool.write_pool().as_ref())
    .await?;
    Ok(())
}

async fn browser_session(p: &Person) -> anyhow::Result<Value> {
    let (status, v) = sign_in(p, 30).await?;
    assert_eq!(status, StatusCode::OK, "{v}");
    Ok(claims(v["access_token"].as_str().unwrap_or_default()))
}

#[tokio::test]
async fn the_code_grant_of_a_first_party_web_client_mints_a_browser_session() -> anyhow::Result<()>
{
    let p = person(false).await?;
    mark(&p, true).await?;
    let c = browser_session(&p).await?;
    assert_eq!(c["browser_session"], Value::Bool(true), "{c}");
    assert!(c.get("ui_session").is_none(), "{c}");
    assert_eq!(c["client_id"].as_str(), Some(p.client.client_id.as_str()));
    Ok(())
}

#[tokio::test]
async fn an_ordinary_or_undeclared_client_mints_no_browser_session() -> anyhow::Result<()> {
    let ordinary = person(false).await?;
    let c = browser_session(&ordinary).await?;
    assert_ne!(c["browser_session"], Value::Bool(true), "{c}");

    let undeclared = person(false).await?;
    mark(&undeclared, false).await?;
    let c = browser_session(&undeclared).await?;
    assert_ne!(c["browser_session"], Value::Bool(true), "{c}");
    Ok(())
}
