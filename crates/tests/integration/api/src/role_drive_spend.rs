//! A remote role's held Drive write against the outcome of its owner's
//! answer: an allowed rename runs exactly once and the document carries it,
//! a denied one leaves the document as it was, and a write that fails after
//! its allow was spent is answered `409` `approval_spent_write_failed`, its
//! allow stays spent, and a new allowed ask for the write admits it.

use anyhow::Result;
use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use systemprompt_files_entry::http::documents::DocumentsState;
use systemprompt_identifiers::DocumentId;
use systemprompt_models::sessions::{ApprovalDecision, DriveWrite, HELD_WRITE_FAILED};
use systemprompt_test_fixtures::AuthedFixture;

use super::documents::{app, create_markdown, id_of, request, send};
use super::role_drive_hold::{Write, allowed, error_key, fixture, held, role_app, send_write};
use super::role_held_calls::{decide_with, session};

fn rename(id: &str, name: &str) -> Result<Write> {
    let document_id: DocumentId = serde_json::from_value(json!(id))?;
    Ok(Write {
        method: Method::PATCH,
        uri: format!("/{id}"),
        body: Some(json!({ "name": name })),
        held: DriveWrite::Rename {
            document_id,
            name: name.to_owned(),
        },
    })
}

async fn name_of(state: &DocumentsState, owner: &AuthedFixture, id: &str) -> Result<Value> {
    let read = send(
        app(state, owner),
        request(Method::GET, &format!("/{id}")).body(Body::empty())?,
    )
    .await?;
    assert_eq!(read.status, StatusCode::OK);
    Ok(read.json()["document"]["name"].clone())
}

#[tokio::test]
async fn a_remote_roles_allowed_drive_write_runs_exactly_once() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-once").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let id = id_of(&created);
    let role = || role_app(&state, &owner.user_id, &context_id);
    let write = rename(&id, "once.md")?;
    let call = allowed(&ledger, (&owner.user_id, &context_id), &write).await?;

    let first = send_write(role(), &write, Some(&call)).await?;
    assert_eq!(first.status, StatusCode::OK, "{}", first.json());
    assert_eq!(name_of(&state, &owner, &id).await?, json!("once.md"));

    let again = rename(&id, "once.md")?;
    let second = send_write(role(), &again, Some(&call)).await?;
    assert_eq!(second.status, StatusCode::FORBIDDEN);
    assert_eq!(error_key(&second), "approval_spent");
    Ok(())
}

#[tokio::test]
async fn a_remote_roles_denied_drive_write_leaves_the_document_unchanged() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-denied").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let id = id_of(&created);
    let write = rename(&id, "denied.md")?;
    let call = held(&ledger, (&owner.user_id, &context_id), &write).await?;
    decide_with(
        &ledger,
        (&owner.user_id, &call),
        ApprovalDecision::Deny { feedback: None },
        &write.input()?,
    )
    .await?;

    let reply = send_write(
        role_app(&state, &owner.user_id, &context_id),
        &write,
        Some(&call),
    )
    .await?;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(error_key(&reply), "approval_denied");
    assert_eq!(
        name_of(&state, &owner, &id).await?,
        created["document"]["name"]
    );
    Ok(())
}

#[tokio::test]
async fn a_write_failing_after_its_allow_is_spent_is_refused_distinctly_and_asked_again()
-> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-failed").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let id = id_of(&created);
    let role = || role_app(&state, &owner.user_id, &context_id);
    let invalid = rename(&id, "")?;
    let call = allowed(&ledger, (&owner.user_id, &context_id), &invalid).await?;

    let failed = send_write(role(), &invalid, Some(&call)).await?;
    assert_eq!(failed.status, StatusCode::CONFLICT, "{}", failed.json());
    assert_eq!(error_key(&failed), HELD_WRITE_FAILED);
    let replayed = send_write(role(), &invalid, Some(&call)).await?;
    assert_eq!(error_key(&replayed), "approval_spent");
    assert_eq!(
        name_of(&state, &owner, &id).await?,
        created["document"]["name"]
    );

    let valid = rename(&id, "asked-again.md")?;
    let asked = allowed(&ledger, (&owner.user_id, &context_id), &valid).await?;
    let passed = send_write(role(), &valid, Some(&asked)).await?;
    assert_eq!(passed.status, StatusCode::OK, "{}", passed.json());
    assert_eq!(name_of(&state, &owner, &id).await?, json!("asked-again.md"));
    Ok(())
}
