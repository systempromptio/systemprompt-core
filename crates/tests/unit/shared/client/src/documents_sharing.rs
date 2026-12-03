//! Tests for a document's sharing, links, invites, pages and edits on
//! `PhoneClient`: the route, query and body each call sends and the answer it
//! decodes.

use systemprompt_client::{PageView, PhoneClient};
use systemprompt_identifiers::{
    DocumentFolderId, DocumentId, DocumentInviteId, DocumentRevisionId, PublicLinkId, SessionToken,
    UserId,
};
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::documents::client::{
    ContentFormat, CopyDocumentRequest, EditOutcome, EditRequest, InviteRequest, PublicLinkRequest,
    ShareRequest,
};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DOCUMENT: &str = "0b6f8a52-1c1e-4f43-9a4b-6a8d2b1f0c11";
const REVISION: &str = "7a1e2b3c-4d5e-4f60-8172-839405162738";
const HEAD: &str = "9f8e7d6c-5b4a-4392-8170-6f5e4d3c2b1a";
const LINK: &str = "5d2c9e7a-3b4f-4c8e-8f1a-2e6b7c9d0a12";
const INVITE: &str = "3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f";
const FOLDER: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";
const OWNER: &str = "6f5e4d3c-2b1a-4f9e-8d7c-6b5a49382716";
const AT: &str = "2026-12-01T09:00:00Z";

fn phone(server: &MockServer) -> PhoneClient {
    PhoneClient::new(&server.uri(), SessionToken::new("session-token")).unwrap()
}

fn id() -> DocumentId {
    DocumentId::new(DOCUMENT)
}

fn at(rest: &str) -> String {
    format!("/api/v1/documents/{DOCUMENT}{rest}")
}

fn document() -> serde_json::Value {
    serde_json::json!({
        "id": DOCUMENT,
        "name": "Plan",
        "format": "markdown",
        "mime_type": "text/markdown",
        "head_revision_id": HEAD,
        "owner_user_id": OWNER,
        "created_at": AT,
        "updated_at": AT
    })
}

fn revision() -> serde_json::Value {
    serde_json::json!({
        "id": HEAD,
        "document_id": DOCUMENT,
        "content_sha256": "abc",
        "author_user_id": OWNER,
        "actor_kind": "user",
        "origin_kind": "edit",
        "created_at": AT
    })
}

#[tokio::test]
async fn sharing_posts_the_grant_and_revoking_names_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(at("/grants")))
        .and(header("Authorization", "Bearer session-token"))
        .and(body_json(serde_json::json!({
            "subject_kind": "user", "subject_value": OWNER, "level": "edit"
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "g1", "subject_kind": "user", "subject_value": OWNER
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(at("/grants")))
        .and(query_param("grant_id", "g1"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let client = phone(&server);

    let made = client
        .share_document(
            &id(),
            &ShareRequest {
                subject_kind: "user".to_owned(),
                subject_value: OWNER.to_owned(),
                level: AccessLevel::Edit.as_str().to_owned(),
            },
        )
        .await
        .unwrap();
    client.revoke_document_grant(&id(), &made.id).await.unwrap();

    assert_eq!(made.id, "g1");
}

#[tokio::test]
async fn the_access_answer_lists_grants() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(at("/access")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "document_id": DOCUMENT,
            "owner": OWNER,
            "my_access": "own",
            "grants": [{
                "grant_id": "g1", "subject_kind": "user", "subject_value": OWNER,
                "level": "view", "granted_by": OWNER, "granted_at": AT
            }]
        })))
        .mount(&server)
        .await;

    let access = phone(&server).read_document_access(&id()).await.unwrap();

    assert_eq!(access.my_access, "own");
    assert_eq!(access.grants.len(), 1);
    assert!(access.inherited.is_empty());
}

#[tokio::test]
async fn a_public_link_is_made_listed_and_revoked() {
    let server = MockServer::start().await;
    let link = serde_json::json!({
        "id": LINK, "document_id": DOCUMENT, "has_password": true, "expires_at": AT,
        "created_by": OWNER, "created_at": AT, "open_count": 0
    });
    Mock::given(method("POST"))
        .and(path(at("/public-links")))
        .and(body_json(
            serde_json::json!({ "password": "s3", "days": 7 }),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "link": link, "token": "tok", "path": "/s/tok"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(at("/public-links")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "links": [link] })),
        )
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(at(&format!("/public-links/{LINK}"))))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let client = phone(&server);

    let made = client
        .create_document_public_link(
            &id(),
            &PublicLinkRequest {
                password: Some("s3".to_owned()),
                days: Some(7),
            },
        )
        .await
        .unwrap();
    let listed = client.list_document_public_links(&id()).await.unwrap();
    client
        .revoke_document_public_link(&id(), &PublicLinkId::new(LINK))
        .await
        .unwrap();

    assert_eq!(made.path, "/s/tok");
    assert_eq!(listed.links, vec![made.link]);
}

#[tokio::test]
async fn an_invite_is_made_and_revoked() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(at("/invites")))
        .and(body_json(
            serde_json::json!({ "email": "a@example.com", "level": "comment" }),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "invite": {
                "id": INVITE, "document_id": DOCUMENT, "email": "a@example.com",
                "level": "comment", "invited_by": OWNER, "created_at": AT, "expires_at": AT
            },
            "token": "tok",
            "path": "/invite/tok"
        })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(at(&format!("/invites/{INVITE}"))))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let client = phone(&server);

    let made = client
        .create_document_invite(
            &id(),
            &InviteRequest {
                email: "a@example.com".to_owned(),
                level: AccessLevel::Comment,
                days: None,
            },
        )
        .await
        .unwrap();
    client
        .revoke_document_invite(&id(), &DocumentInviteId::new(INVITE))
        .await
        .unwrap();

    assert_eq!(made.invite.level, AccessLevel::Comment);
    assert_eq!(made.invite.id, DocumentInviteId::new(INVITE));
}

#[tokio::test]
async fn people_are_found_by_query_for_a_document() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/documents/people"))
        .and(query_param("query", "ada"))
        .and(query_param("limit", "5"))
        .and(query_param("document_id", DOCUMENT))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "people": [{ "user_id": OWNER, "name": "Ada" }]
        })))
        .mount(&server)
        .await;

    let found = phone(&server)
        .find_document_people("ada", Some(5), Some(&id()))
        .await
        .unwrap();

    assert_eq!(found.people[0].name.as_deref(), Some("Ada"));
}

#[tokio::test]
async fn a_copy_names_its_folder_and_a_transfer_its_owner() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(at("/copy")))
        .and(body_json(
            serde_json::json!({ "name": "Plan (copy)", "folder_id": FOLDER }),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "document": document(), "revision": revision()
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(at("/transfer")))
        .and(body_json(serde_json::json!({ "transfer_to": OWNER })))
        .respond_with(ResponseTemplate::new(200).set_body_json(document()))
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path(at("")))
        .and(body_json(serde_json::json!({ "folder_id": null })))
        .respond_with(ResponseTemplate::new(200).set_body_json(document()))
        .expect(1)
        .mount(&server)
        .await;
    let client = phone(&server);
    let folder = DocumentFolderId::new(FOLDER);

    let copied = client
        .copy_document(
            &id(),
            &CopyDocumentRequest {
                name: Some("Plan (copy)"),
                folder_id: Some(&folder),
            },
        )
        .await
        .unwrap();
    let transferred = client
        .transfer_document(&id(), &UserId::new(OWNER))
        .await
        .unwrap();
    let lifted = client.move_document(&id(), None).await.unwrap();

    assert_eq!(copied.revision.id, DocumentRevisionId::new(HEAD));
    assert_eq!(transferred.owner_user_id, UserId::new(OWNER));
    assert_eq!(lifted.folder_id, None);
}

#[tokio::test]
async fn a_pdf_and_a_rendered_page_name_their_revision() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(at("/content")))
        .and(query_param("format", "pdf"))
        .and(query_param("revision", REVISION))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/pdf")
                .insert_header("etag", format!("W/\"{REVISION}\"").as_str())
                .set_body_bytes(b"%PDF".to_vec()),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(at("/export/markdown")))
        .respond_with(ResponseTemplate::new(200).set_body_string("# Plan"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(at("/rendered")))
        .and(header("Accept", "text/html"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-security-policy", "default-src 'none'")
                .insert_header("x-document-content-sha256", "abc")
                .set_body_string("<p>Plan</p>"),
        )
        .mount(&server)
        .await;
    let client = phone(&server);
    let revision = DocumentRevisionId::new(REVISION);

    let pdf = client
        .read_document_content(&id(), ContentFormat::Pdf, Some(&revision))
        .await
        .unwrap();
    let markdown = client
        .read_document_content(&id(), ContentFormat::Markdown, None)
        .await
        .unwrap();
    let page = client
        .read_document_page(&id(), PageView::Rendered, None)
        .await
        .unwrap();

    assert_eq!(pdf.bytes, b"%PDF");
    assert_eq!(pdf.revision.as_deref(), Some(REVISION));
    assert_eq!(markdown.bytes, b"# Plan");
    assert_eq!(page.html, "<p>Plan</p>");
    assert_eq!(
        page.content_security_policy.as_deref(),
        Some("default-src 'none'")
    );
    assert_eq!(page.sha256.as_deref(), Some("abc"));
}

#[tokio::test]
async fn a_restore_lands_or_is_left_as_a_proposal_by_status() {
    let landing = MockServer::start().await;
    let proposing = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(at("/edits")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "revision": revision() })),
        )
        .mount(&landing)
        .await;
    Mock::given(method("POST"))
        .and(path(at("/edits")))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "proposal": {
                "id": LINK, "document_id": DOCUMENT, "base_revision_id": HEAD,
                "proposed_revision_id": REVISION, "proposer": "user", "actor_kind": "user",
                "status": "open", "created_at": AT
            },
            "revision": revision()
        })))
        .mount(&proposing)
        .await;
    let request = EditRequest::restore(
        &DocumentRevisionId::new(REVISION),
        Some(&DocumentRevisionId::new(HEAD)),
    );

    let landed = phone(&landing)
        .edit_document(&id(), &request)
        .await
        .unwrap();
    let proposed = phone(&proposing)
        .edit_document(&id(), &request)
        .await
        .unwrap();

    assert!(matches!(landed, EditOutcome::Landed(_)));
    assert!(landed.proposal().is_none());
    assert!(matches!(proposed, EditOutcome::Proposed(_)));
    assert_eq!(proposed.revision().id, DocumentRevisionId::new(HEAD));
}

#[tokio::test]
async fn revisions_are_listed_and_a_trashed_document_is_restored() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(at("/revisions")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "revisions": [revision()] })),
        )
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(at("")))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(at("/untrash")))
        .respond_with(ResponseTemplate::new(200).set_body_json(document()))
        .expect(1)
        .mount(&server)
        .await;
    let client = phone(&server);

    let listed = client.list_document_revisions(&id()).await.unwrap();
    client.trash_document(&id()).await.unwrap();
    let restored = client.untrash_document(&id()).await.unwrap();

    assert_eq!(listed.revisions.len(), 1);
    assert_eq!(restored.id, id());
}
