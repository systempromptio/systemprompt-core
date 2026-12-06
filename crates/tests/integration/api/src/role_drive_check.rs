//! `POST /held-writes/check` answers what a role's write would get from the
//! document layer, before its owner is asked.
//!
//! It answers `204` for a write that may reach
//! its hold, the write's own refusal for one the agent policy refuses (the
//! write records that refusal, the check does not), the
//! write's own not-found for a document the role cannot read, and the role
//! checks that need no held call. It opens no hold and changes nothing.

use anyhow::Result;
use axum::body::Body;
use axum::http::{Method, StatusCode, header};
use serde_json::Value;
use systemprompt_database::DbPool;
use systemprompt_extension::router::role_hold::{MAPPED, ROLE_PROBES, is_mapped};
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::{DriveWrite, ROLE_PURPOSE_PREFIX};
use systemprompt_test_fixtures::seed_bridge_credential;

use super::common::request_context;
use super::documents::{Reply, create_markdown, head_of, id_of, request, send};
use super::role_drive_hold::{
    Write, error_key, fixture, held, role_app, send_write, unchanged, writes,
};
use super::role_held_calls::session;

const CHECK: &str = "/held-writes/check";

async fn check(app: axum::Router, write: &DriveWrite) -> Result<Reply> {
    let req = request(Method::POST, CHECK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(write)?))?;
    send(app, req).await
}

async fn holds(pool: &DbPool, context_id: &ContextId) -> Result<i64> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM approval_requests WHERE context_id = $1")
            .bind(context_id.as_str())
            .fetch_one(pool.write_pool().as_ref())
            .await?;
    Ok(count)
}

async fn decisions(pool: &DbPool, user: &UserId) -> Result<i64> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM governance_decisions WHERE user_id = $1")
            .bind(user.as_str())
            .fetch_one(pool.write_pool().as_ref())
            .await?;
    Ok(count)
}

fn same_answer(write: &Write, checked: &Reply, written: &Reply) {
    assert_eq!(
        checked.status,
        written.status,
        "{} {}",
        write.uri,
        checked.json()
    );
    assert_eq!(error_key(checked), error_key(written), "{}", write.uri);
    assert_eq!(
        checked.json()["message"],
        written.json()["message"],
        "{}",
        write.uri
    );
}

#[tokio::test]
async fn a_write_that_may_reach_its_hold_is_answered_204_and_opens_none() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-check-allowed").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let all = writes(&id_of(&created), &head_of(&created))?;
    let before = decisions(&ledger.pool, &owner.user_id).await?;

    for write in all.iter().filter(|write| {
        matches!(
            write.held,
            DriveWrite::Rename { .. } | DriveWrite::Comment { .. }
        )
    }) {
        let reply = check(role_app(&state, &owner.user_id, &context_id), &write.held).await?;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", write.uri);
    }
    assert_eq!(holds(&ledger.pool, &context_id).await?, 0);
    assert_eq!(decisions(&ledger.pool, &owner.user_id).await?, before);
    unchanged(&state, &owner, &created).await
}

#[tokio::test]
async fn a_policy_refused_write_gets_the_writes_refusal_and_no_hold() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-check-policy").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let role = || role_app(&state, &owner.user_id, &context_id);

    for write in writes(&id_of(&created), &head_of(&created))? {
        if !matches!(
            write.held,
            DriveWrite::Trash { .. } | DriveWrite::Move { .. }
        ) {
            continue;
        }
        let before = decisions(&ledger.pool, &owner.user_id).await?;
        let opened = holds(&ledger.pool, &context_id).await?;
        let checked = check(role(), &write.held).await?;
        let recorded = decisions(&ledger.pool, &owner.user_id).await? - before;
        assert_eq!(checked.status, StatusCode::FORBIDDEN, "{}", write.uri);
        assert_eq!(error_key(&checked), "agent_forbidden", "{}", write.uri);
        assert_eq!(
            holds(&ledger.pool, &context_id).await?,
            opened,
            "{} opens no hold",
            write.uri
        );

        let pending = held(&ledger, (&owner.user_id, &context_id), &write).await?;
        let mid = decisions(&ledger.pool, &owner.user_id).await?;
        let written = send_write(role(), &write, Some(&pending)).await?;
        same_answer(&write, &checked, &written);
        let by_write = decisions(&ledger.pool, &owner.user_id).await? - mid;
        assert_eq!(
            by_write,
            recorded + 1,
            "{} records one hard-rule decision the check does not",
            write.uri
        );
    }
    unchanged(&state, &owner, &created).await
}

#[tokio::test]
async fn a_document_the_role_cannot_read_is_not_found_as_on_the_write() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-check-unreadable").await?;
    let stranger = seed_bridge_credential(&ledger.pool, "role-drive-check-stranger").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let foreign = create_markdown(&state, &stranger).await?;
    let role = || role_app(&state, &owner.user_id, &context_id);

    let mut all = writes(&id_of(&foreign), &head_of(&foreign))?;
    let rename = all.swap_remove(1);
    let checked = check(role(), &rename.held).await?;
    assert_eq!(checked.status, StatusCode::NOT_FOUND, "{}", checked.json());

    let pending = held(&ledger, (&owner.user_id, &context_id), &rename).await?;
    let written = send_write(role(), &rename, Some(&pending)).await?;
    same_answer(&rename, &checked, &written);
    unchanged(&state, &stranger, &foreign).await
}

#[tokio::test]
async fn the_role_checks_that_need_no_held_call_refuse_the_check() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-check-gate").await?;
    let created = create_markdown(&state, &owner).await?;
    let mut all = writes(&id_of(&created), &head_of(&created))?;
    let rename = all.swap_remove(1);

    let sessionless = state.documents(
        request_context(owner.user_id.as_str()).with_caller_purpose(ROLE_PURPOSE_PREFIX.to_owned()),
    );
    let reply = check(sessionless, &rename.held).await?;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(error_key(&reply), "approval_other_session");

    let context_id = session(&ledger, &owner.user_id).await?;
    let reply = check(role_app(&state, &owner.user_id, &context_id), &rename.held).await?;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.json());
    assert!(is_mapped(&Method::POST, CHECK));
    assert!(is_mapped(
        &Method::POST,
        "/api/v1/documents/held-writes/check"
    ));
    assert!(!is_mapped(&Method::PUT, CHECK));
    assert_eq!(ROLE_PROBES, [("POST", CHECK)]);
    assert!(!MAPPED.iter().any(|(_, route)| *route == CHECK));

    let malformed = request(Method::POST, CHECK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{"))?;
    let reply = send(role_app(&state, &owner.user_id, &context_id), malformed).await?;
    assert!(reply.status.is_client_error(), "{}", reply.status);
    assert!(
        reply.json().is_object(),
        "the refusal is the JSON error body"
    );
    Ok(())
}

#[test]
fn a_check_body_is_the_held_write_itself() -> Result<()> {
    let write = DriveWrite::Trash {
        document_id: serde_json::from_value(Value::from("6f1c2b8e-1d2a-4c3b-9e8f-0a1b2c3d4e5f"))?,
    };
    let read: DriveWrite = serde_json::from_value(serde_json::to_value(&write)?)?;
    assert_eq!(read, write);
    Ok(())
}
