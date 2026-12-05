//! A remote role's Drive writes through the document routes are held for its
//! owner: each mapped write (trash, rename, move, create, comment, propose an
//! edit) naming no held call, or one its owner has not allowed, is refused
//! and changes nothing; the owner's allow of exactly that write admits it
//! once and a second request naming it is refused `approval_spent`; a trash
//! or a move the agent access policy grants no role is refused
//! `agent_forbidden` before the hold, however often it is sent; a body
//! that differs from the held write, a write no `DriveWrite` expresses and
//! another session's allow admit nothing; and every write route the routes
//! do not map, a planted one and the upload writes included, refuses a role
//! before its handler with the role gate's refusal.

use anyhow::Result;
use axum::body::Body;
use axum::http::{Method, StatusCode, header};
use axum::routing::post;
use axum::{Extension, Router};
use serde_json::{Value, json};
use systemprompt_extension::router::role_hold::{MAPPED, is_mapped, refuse_unmapped};
use systemprompt_files_entry::http::documents::folders_routes;
use systemprompt_identifiers::{CallId, ContextId, DocumentId, UserId};
use systemprompt_models::documents::client::DriveAnchor;
use systemprompt_models::sessions::{ApprovalDecision, DriveWrite, HELD_CALL_HEADER, role_purpose};
use systemprompt_test_fixtures::{AuthedFixture, seed_bridge_credential};
use tower::ServiceExt;

use super::common::{request_context, setup_ctx};
use super::documents::{Reply, app, create_markdown, head_of, id_of, request, send};
use super::role_held_calls::{Ledger, decide_with, hold_with, mount, session};
use crate::served_set::ServedDocuments;

const ROLE_REFUSAL: &str = "a remote role's credential does not reach this route";

pub(super) struct Write {
    pub(super) method: Method,
    pub(super) uri: String,
    // JSON: the request body the role sends.
    pub(super) body: Option<Value>,
    pub(super) held: DriveWrite,
}

impl Write {
    pub(super) fn input(&self) -> Result<Value> {
        Ok(serde_json::to_value(&self.held)?)
    }
}

pub(super) fn writes(id: &str, head: &str) -> Result<Vec<Write>> {
    let document_id: DocumentId = serde_json::from_value(json!(id))?;
    let ops = json!([{ "op": "append_markdown", "markdown": "held" }]);
    Ok(vec![
        Write {
            method: Method::DELETE,
            uri: format!("/{id}"),
            body: None,
            held: DriveWrite::Trash {
                document_id: document_id.clone(),
            },
        },
        Write {
            method: Method::PATCH,
            uri: format!("/{id}"),
            body: Some(json!({ "name": "renamed.md" })),
            held: DriveWrite::Rename {
                document_id: document_id.clone(),
                name: "renamed.md".to_owned(),
            },
        },
        Write {
            method: Method::PATCH,
            uri: format!("/{id}"),
            body: Some(json!({ "folder_id": null })),
            held: DriveWrite::Move {
                document_id: document_id.clone(),
                folder_id: None,
            },
        },
        Write {
            method: Method::POST,
            uri: "/".to_owned(),
            body: Some(json!({ "template_id": "blank-markdown", "name": "held.md" })),
            held: DriveWrite::Create {
                name: "held.md".to_owned(),
                template_id: "blank-markdown".to_owned(),
                folder_id: None,
            },
        },
        Write {
            method: Method::POST,
            uri: format!("/{id}/comments"),
            body: Some(json!({ "body": "look here", "anchor": { "node": "n-held" } })),
            held: DriveWrite::Comment {
                document_id: document_id.clone(),
                body: "look here".to_owned(),
                anchor: DriveAnchor {
                    node: "n-held".to_owned(),
                    find: None,
                },
            },
        },
        Write {
            method: Method::POST,
            uri: format!("/{id}/edits"),
            body: Some(json!({ "ops": ops, "mode": "propose", "base_revision": head })),
            held: DriveWrite::ProposeEdit {
                document_id,
                base_revision: Some(serde_json::from_value(json!(head))?),
                ops: serde_json::from_value(ops)?,
                message: None,
            },
        },
    ])
}

pub(super) async fn fixture(label: &str) -> Result<(ServedDocuments, Ledger, AuthedFixture)> {
    let (pool, ctx) = setup_ctx().await?;
    let state = crate::common::documents_state(&ctx)?;
    let owner = seed_bridge_credential(&pool, label).await?;
    let ledger = mount(&pool, ctx, super::routes_sessions::permitting()?);
    Ok((state, ledger, owner))
}

pub(super) fn role_app(state: &ServedDocuments, owner: &UserId, context_id: &ContextId) -> Router {
    state.documents(request_context(owner.as_str()).with_caller_purpose(role_purpose(context_id)))
}

pub(super) async fn send_write(app: Router, write: &Write, held: Option<&CallId>) -> Result<Reply> {
    let mut builder = request(write.method.clone(), &write.uri);
    if let Some(held) = held {
        builder = builder.header(HELD_CALL_HEADER, held.as_str());
    }
    let req = match &write.body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))?,
        None => builder.body(Body::empty())?,
    };
    send(app, req).await
}

pub(super) fn error_key(reply: &Reply) -> String {
    reply.json()["error_key"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

const fn refused_by_the_policy(write: &Write) -> bool {
    matches!(
        write.held,
        DriveWrite::Trash { .. } | DriveWrite::Move { .. }
    )
}

fn assert_policy_refusal(write: &Write, reply: &Reply) {
    assert_eq!(
        reply.status,
        StatusCode::FORBIDDEN,
        "{} {}",
        write.uri,
        reply.json()
    );
    assert_eq!(
        error_key(reply),
        "agent_forbidden",
        "{} {}",
        write.uri,
        reply.json()
    );
}

fn assert_refused(write: &Write, reply: &Reply) {
    if refused_by_the_policy(write) {
        assert_policy_refusal(write, reply);
    } else {
        assert!(refused_by_the_hold(reply), "{} {}", write.uri, reply.json());
    }
}

fn refused_by_the_hold(reply: &Reply) -> bool {
    let key = error_key(reply);
    reply.status == StatusCode::FORBIDDEN
        && (key.starts_with("approval_") || key == "write_not_holdable")
}

pub(super) async fn unchanged(
    state: &ServedDocuments,
    owner: &AuthedFixture,
    created: &Value,
) -> Result<()> {
    let (id, head) = (id_of(created), head_of(created));
    let read = send(
        app(state, owner),
        request(Method::GET, &format!("/{id}")).body(Body::empty())?,
    )
    .await?;
    assert_eq!(read.status, StatusCode::OK, "the document is not trashed");
    assert_eq!(
        read.headers
            .get(header::ETAG)
            .and_then(|tag| tag.to_str().ok()),
        Some(format!("\"{head}\"").as_str()),
        "the document's head is unchanged"
    );
    assert_eq!(read.json()["document"]["name"], created["document"]["name"]);
    Ok(())
}

pub(super) async fn held(
    ledger: &Ledger,
    (owner, context_id): (&UserId, &ContextId),
    write: &Write,
) -> Result<CallId> {
    hold_with(
        ledger,
        (owner, context_id),
        Some(&write.held.target()),
        &write.input()?,
    )
    .await
}

pub(super) async fn allowed(
    ledger: &Ledger,
    (owner, context_id): (&UserId, &ContextId),
    write: &Write,
) -> Result<CallId> {
    let call = held(ledger, (owner, context_id), write).await?;
    decide_with(
        ledger,
        (owner, &call),
        ApprovalDecision::Allow,
        &write.input()?,
    )
    .await?;
    Ok(call)
}

#[tokio::test]
async fn a_role_drive_write_naming_no_allowed_held_call_is_refused_and_changes_nothing()
-> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-refused").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let (id, head) = (id_of(&created), head_of(&created));
    let role = || role_app(&state, &owner.user_id, &context_id);

    for write in writes(&id, &head)? {
        let unnamed = send_write(role(), &write, None).await?;
        assert_eq!(unnamed.status, StatusCode::FORBIDDEN, "{}", write.uri);
        assert_eq!(error_key(&unnamed), "approval_missing", "{}", write.uri);

        let pending = held(&ledger, (&owner.user_id, &context_id), &write).await?;
        let named = send_write(role(), &write, Some(&pending)).await?;
        assert_refused(&write, &named);

        let denied = held(&ledger, (&owner.user_id, &context_id), &write).await?;
        decide_with(
            &ledger,
            (&owner.user_id, &denied),
            ApprovalDecision::Deny { feedback: None },
            &write.input()?,
        )
        .await?;
        let refused = send_write(role(), &write, Some(&denied)).await?;
        assert_refused(&write, &refused);
    }

    unchanged(&state, &owner, &created).await
}

#[tokio::test]
async fn a_role_drive_write_its_owner_allowed_passes_the_hold_exactly_once() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-allowed").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let role = || role_app(&state, &owner.user_id, &context_id);

    for index in 0..DriveWrite::TOOLS.len() {
        let created = create_markdown(&state, &owner).await?;
        let mut all = writes(&id_of(&created), &head_of(&created))?;
        let write = all.swap_remove(index);
        let call = allowed(&ledger, (&owner.user_id, &context_id), &write).await?;

        let first = send_write(role(), &write, Some(&call)).await?;
        let second = send_write(role(), &write, Some(&call)).await?;
        if refused_by_the_policy(&write) {
            assert_policy_refusal(&write, &first);
            assert_policy_refusal(&write, &second);
            continue;
        }
        assert!(
            !refused_by_the_hold(&first) && first.status != StatusCode::FORBIDDEN,
            "{} {}",
            write.uri,
            first.json()
        );
        assert_eq!(second.status, StatusCode::FORBIDDEN, "{}", write.uri);
        assert_eq!(error_key(&second), "approval_spent", "{}", write.uri);
    }
    Ok(())
}

#[tokio::test]
async fn a_role_write_whose_body_differs_from_the_held_write_is_refused() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-other-body").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let mut all = writes(&id_of(&created), &head_of(&created))?;
    let mut rename = all.swap_remove(1);
    let call = allowed(&ledger, (&owner.user_id, &context_id), &rename).await?;

    rename.body = Some(json!({ "name": "something-else.md" }));
    let reply = send_write(
        role_app(&state, &owner.user_id, &context_id),
        &rename,
        Some(&call),
    )
    .await?;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(error_key(&reply), "approval_other_arguments");
    unchanged(&state, &owner, &created).await
}

#[tokio::test]
async fn a_role_write_no_drive_write_expresses_is_refused() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-not-holdable").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let (id, head) = (id_of(&created), head_of(&created));
    let unholdable = [
        (
            Method::PATCH,
            format!("/{id}"),
            json!({ "name": "a.md", "folder_id": null }),
        ),
        (
            Method::POST,
            format!("/{id}/edits"),
            json!({ "ops": [{ "op": "append_markdown", "markdown": "x" }], "mode": "land", "base_revision": head }),
        ),
        (
            Method::POST,
            format!("/{id}/comments"),
            json!({ "body": "hi", "anchor": { "node": "n" }, "mentions": [owner.user_id.as_str()] }),
        ),
        (
            Method::POST,
            "/".to_owned(),
            json!({ "template_id": "blank-markdown", "name": "m.md", "message": "why" }),
        ),
    ];
    for (method, uri, body) in unholdable {
        let write = Write {
            method,
            uri,
            body: Some(body),
            held: DriveWrite::Trash {
                document_id: serde_json::from_value(json!(id))?,
            },
        };
        let reply = send_write(role_app(&state, &owner.user_id, &context_id), &write, None).await?;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", write.uri);
        assert_eq!(error_key(&reply), "write_not_holdable", "{}", write.uri);
    }
    unchanged(&state, &owner, &created).await
}

#[tokio::test]
async fn another_sessions_allow_admits_no_write() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-other-session").await?;
    let holder = session(&ledger, &owner.user_id).await?;
    let other = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let mut all = writes(&id_of(&created), &head_of(&created))?;
    let rename = all.swap_remove(1);
    let call = allowed(&ledger, (&owner.user_id, &holder), &rename).await?;

    let foreign = send_write(
        role_app(&state, &owner.user_id, &other),
        &rename,
        Some(&call),
    )
    .await?;
    assert_eq!(foreign.status, StatusCode::FORBIDDEN);
    assert_eq!(error_key(&foreign), "approval_other_session");
    unchanged(&state, &owner, &created).await?;

    let own = send_write(
        role_app(&state, &owner.user_id, &holder),
        &rename,
        Some(&call),
    )
    .await?;
    assert!(!refused_by_the_hold(&own), "{}", own.json());
    Ok(())
}

#[tokio::test]
async fn every_unmapped_write_route_refuses_a_role_before_its_handler() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-unmapped").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let created = create_markdown(&state, &owner).await?;
    let id = id_of(&created);
    let unmapped = [
        (Method::PUT, format!("/{id}/content")),
        (Method::POST, format!("/{id}/copy")),
        (Method::POST, format!("/{id}/untrash")),
        (Method::POST, "/import".to_owned()),
        (Method::PUT, format!("/{id}/presence")),
        (Method::POST, format!("/{id}/lock")),
        (Method::POST, format!("/{id}/transfer")),
        (Method::PUT, format!("/{id}/agent-cap")),
    ];
    for (method, uri) in unmapped {
        let req = request(method, &uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))?;
        let reply = send(role_app(&state, &owner.user_id, &context_id), req).await?;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{uri}");
        assert!(
            reply.json().to_string().contains(ROLE_REFUSAL),
            "{uri} is refused by the role gate: {}",
            reply.json()
        );
    }

    let (_pool, ctx) = setup_ctx().await?;
    let folders = crate::served_set::served_set(
        &ctx,
        folders_routes(),
        request_context(owner.user_id.as_str()).with_caller_purpose(role_purpose(&context_id)),
    );
    let req = request(Method::POST, "/")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "name": "held" }).to_string()))?;
    let reply = send(folders, req).await?;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.json());
    Ok(())
}

#[tokio::test]
async fn an_upload_write_refuses_a_role_before_its_handler() -> Result<()> {
    let (state, ledger, owner) = fixture("role-drive-upload").await?;
    let context_id = session(&ledger, &owner.user_id).await?;
    let uploads = state.uploads(
        request_context(owner.user_id.as_str()).with_caller_purpose(role_purpose(&context_id)),
    );
    let open = json!({ "name": "held.md", "mime": "text/markdown", "size": 4, "sha256": "00" });
    let writes = [
        (Method::POST, "/".to_owned(), Body::from(open.to_string())),
        (Method::DELETE, "/upload-1".to_owned(), Body::empty()),
    ];
    for (method, uri, body) in writes {
        let req = request(method, &uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)?;
        let reply = send(uploads.clone(), req).await?;
        assert_eq!(
            reply.status,
            StatusCode::FORBIDDEN,
            "{uri}: {}",
            reply.json()
        );
        assert!(
            reply.json().to_string().contains(ROLE_REFUSAL),
            "{uri} is refused before the upload handler: {}",
            reply.json()
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_planted_write_route_refuses_a_role_and_serves_a_read() -> Result<()> {
    let context_id = ContextId::generate();
    let planted = Router::new()
        .route(
            "/{id}/planted",
            post(|| async { StatusCode::OK }).get(|| async { StatusCode::OK }),
        )
        .route_layer(axum::middleware::from_fn(refuse_unmapped))
        .layer(Extension(
            request_context("planted-owner").with_caller_purpose(role_purpose(&context_id)),
        ));

    let written = planted
        .clone()
        .oneshot(request(Method::POST, "/x/planted").body(Body::empty())?)
        .await?;
    assert_eq!(written.status(), StatusCode::FORBIDDEN);
    let read = planted
        .oneshot(request(Method::GET, "/x/planted").body(Body::empty())?)
        .await?;
    assert_eq!(read.status(), StatusCode::OK);
    Ok(())
}

#[test]
fn the_mapped_routes_are_the_held_writes_and_nothing_else() {
    assert_eq!(MAPPED.len(), 5);
    for (verb, route) in MAPPED {
        let method = Method::from_bytes(verb.as_bytes()).expect("a method");
        assert!(is_mapped(&method, route), "{verb} {route}");
        let prefixed = format!("/api/v1/documents{route}");
        assert!(
            is_mapped(&method, prefixed.trim_end_matches('/')),
            "{verb} {route} under the documents prefix"
        );
    }
    assert!(!is_mapped(&Method::POST, "/{id}/planted"));
    assert!(!is_mapped(&Method::PUT, "/{id}/content"));
    assert!(!is_mapped(&Method::POST, "/api/v1/document-folders"));
}
