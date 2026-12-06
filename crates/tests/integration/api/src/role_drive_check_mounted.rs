//! A remote role's held-write check through the real mounted API.
//!
//! The role's purpose-bound bearer reaches `POST /held-writes/check` through
//! the authorization gate by its own allowlist entry (the same bearer is
//! refused on `/import`). An allowed rename answers `204`; a trash the agent
//! policy refuses answers the refusal the real `DELETE` gets and records
//! nothing, while that `DELETE` records one hard-rule decision; another
//! user's document answers the real `PATCH`'s not-found. No approval request is
//! opened and the document is unchanged.

use anyhow::Result;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{CallId, ContextId, UserId};
use systemprompt_models::modules::ApiPaths;
use systemprompt_test_fixtures::seed_bridge_credential;

use super::role_drive_hold::writes;
use super::role_drive_mounted::{
    Answer, Sent, call, create, document_path, id_and_head, mounted, role_bearer, send_write,
    unchanged,
};
use super::role_held_calls::session;

const VOLATILE: [&str; 3] = ["trace_id", "request_id", "timestamp"];

async fn count(pool: &DbPool, sql: &'static str, key: &str) -> Result<i64> {
    let count: i64 = sqlx::query_scalar(sql)
        .bind(key)
        .fetch_one(pool.write_pool().as_ref())
        .await?;
    Ok(count)
}

async fn decisions(pool: &DbPool, user: &UserId) -> Result<i64> {
    count(
        pool,
        "SELECT COUNT(*) FROM governance_decisions WHERE user_id = $1",
        user.as_str(),
    )
    .await
}

async fn holds(pool: &DbPool, context_id: &ContextId) -> Result<i64> {
    count(
        pool,
        "SELECT COUNT(*) FROM approval_requests WHERE context_id = $1",
        context_id.as_str(),
    )
    .await
}

fn stable(answer: &Answer) -> Value {
    let mut body = answer.json();
    if let Some(fields) = body.as_object_mut() {
        for key in VOLATILE {
            fields.remove(key);
        }
    }
    body
}

fn assert_same(checked: &Answer, written: &Answer) {
    assert_eq!(checked.status, written.status, "{}", checked.text);
    assert_eq!(
        stable(checked),
        stable(written),
        "{} / {}",
        checked.text,
        written.text
    );
}

fn checking(write: Value) -> Sent<'static> {
    Sent {
        body: Some(write),
        ..Sent::bare(Method::POST, ApiPaths::DOCUMENT_HELD_WRITE_CHECK.to_owned())
    }
}

#[tokio::test]
async fn a_role_checks_held_writes_through_the_mounted_gate() -> Result<()> {
    let mounted = mounted("role-mounted-check").await?;
    let pool = mounted.ledger.pool.clone();
    let user = mounted.owner.user_id.clone();
    let context_id = session(&mounted.ledger, &user).await?;
    let role = role_bearer(&mounted.owner, &context_id).await?;
    let created = create(&mounted).await?;
    let (id, head) = id_and_head(&created);
    let all = writes(&id, &head)?;
    let (trash, rename) = (&all[0], &all[1]);

    let allowed = call(
        &mounted.app,
        &role,
        checking(serde_json::to_value(&rename.held)?),
    )
    .await?;
    assert_eq!(allowed.status, StatusCode::NO_CONTENT, "{}", allowed.text);

    let before = decisions(&pool, &user).await?;
    let checked = call(
        &mounted.app,
        &role,
        checking(serde_json::to_value(&trash.held)?),
    )
    .await?;
    let by_check = decisions(&pool, &user).await? - before;
    assert_eq!(checked.status, StatusCode::FORBIDDEN, "{}", checked.text);
    assert_eq!(checked.error_key(), "agent_forbidden", "{}", checked.text);
    let unknown = CallId::new(uuid::Uuid::new_v4().to_string());
    let mid = decisions(&pool, &user).await?;
    let written = send_write(&mounted, &role, trash, Some(&unknown)).await?;
    assert_same(&checked, &written);
    assert_eq!(
        decisions(&pool, &user).await? - mid,
        by_check + 1,
        "the refused write records one hard-rule decision the check does not"
    );

    let stranger = seed_bridge_credential(&pool, "role-mounted-check-stranger").await?;
    let foreign = call(
        &mounted.app,
        &stranger.jwt,
        Sent {
            body: Some(json!({ "template_id": "blank-markdown", "name": "foreign.md" })),
            ..Sent::bare(Method::POST, ApiPaths::DOCUMENTS.to_owned())
        },
    )
    .await?;
    assert_eq!(foreign.status, StatusCode::CREATED, "{}", foreign.text);
    let (foreign_id, foreign_head) = id_and_head(&foreign.json());
    let foreign_rename = writes(&foreign_id, &foreign_head)?.swap_remove(1);
    let missing = call(
        &mounted.app,
        &role,
        checking(serde_json::to_value(&foreign_rename.held)?),
    )
    .await?;
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{}", missing.text);
    let patched = send_write(&mounted, &role, &foreign_rename, Some(&unknown)).await?;
    assert_same(&missing, &patched);

    let import = call(
        &mounted.app,
        &role,
        Sent {
            body: Some(json!({})),
            ..Sent::bare(Method::POST, document_path("/import"))
        },
    )
    .await?;
    assert_eq!(import.status, StatusCode::FORBIDDEN, "{}", import.text);

    assert_eq!(holds(&pool, &context_id).await?, 0);
    unchanged(&mounted, &created).await
}
