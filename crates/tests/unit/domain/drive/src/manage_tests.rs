use serde_json::json;
use systemprompt_drive::EditOutcome;
use systemprompt_drive::client::{InviteRequest, PublicLinkRequest};
use systemprompt_identifiers::{
    ContextId, DocumentCommentId, DocumentFolderId, DocumentInviteId, PublicLinkId, UserId,
};
use systemprompt_models::documents::AccessLevel;

use crate::support::{
    DOC, FakeInstance, FakeRequest, FakeResponse, REV, REV2, document_id, revision_id,
};

const FOLDER: &str = "30000000-0000-4000-8000-000000000001";
const LINK: &str = "40000000-0000-4000-8000-000000000001";
const INVITE: &str = "50000000-0000-4000-8000-000000000001";
const COMMENT: &str = "60000000-0000-4000-8000-000000000001";
const CONTEXT: &str = "5d1e7c2a-8b3f-4a6d-9e0c-1f2a3b4c5d6e";

fn query_of(request: &FakeRequest) -> String {
    request
        .target
        .split_once('?')
        .map_or_else(String::new, |(_, query)| query.to_owned())
}

fn document_json() -> serde_json::Value {
    json!({
        "id": DOC, "folder_id": null, "name": "Plan", "format": "markdown",
        "mime_type": "text/markdown", "head_revision_id": REV, "template_id": null,
        "owner_user_id": "user-1", "created_at": "2026-12-01T00:00:00Z",
        "updated_at": "2026-12-01T00:00:00Z"
    })
}

fn comment_json() -> serde_json::Value {
    json!({
        "id": COMMENT, "document_id": DOC, "author_user_id": "user-1",
        "body": "ok", "status": "open", "created_at": "2026-12-01T00:00:00Z"
    })
}

#[tokio::test]
async fn a_rename_patches_only_the_name() {
    let fake = FakeInstance::start(|_| FakeResponse::json(200, &document_json())).await;
    let renamed = fake
        .drive()
        .rename(&document_id(DOC), "Plan")
        .await
        .unwrap();
    assert_eq!(renamed.name, "Plan");
    let sent = fake.last();
    assert_eq!(sent.method, "PATCH");
    assert_eq!(sent.path(), format!("/api/v1/documents/{DOC}"));
    assert_eq!(sent.json(), json!({ "name": "Plan" }));
}

#[tokio::test]
async fn a_move_names_its_folder_or_null_for_the_root() {
    let fake = FakeInstance::start(|_| FakeResponse::json(200, &document_json())).await;
    let folder = DocumentFolderId::new(FOLDER);
    fake.drive()
        .move_document(&document_id(DOC), Some(&folder))
        .await
        .unwrap();
    assert_eq!(fake.last().json(), json!({ "folder_id": FOLDER }));
    fake.drive()
        .move_document(&document_id(DOC), None)
        .await
        .unwrap();
    assert_eq!(fake.last().json(), json!({ "folder_id": null }));
}

#[tokio::test]
async fn a_folder_is_renamed_and_moved_on_its_own_route() {
    let folder_json = json!({
        "id": FOLDER, "parent_id": null, "name": "Specs", "owner_user_id": "user-1",
        "created_at": "2026-12-01T00:00:00Z", "updated_at": "2026-12-01T00:00:00Z"
    });
    let fake = FakeInstance::start(move |_| FakeResponse::json(200, &folder_json)).await;
    let folder = DocumentFolderId::new(FOLDER);
    fake.drive().rename_folder(&folder, "Specs").await.unwrap();
    assert_eq!(
        fake.last().path(),
        format!("/api/v1/document-folders/{FOLDER}")
    );
    assert_eq!(fake.last().json(), json!({ "name": "Specs" }));
    fake.drive().move_folder(&folder, None).await.unwrap();
    assert_eq!(fake.last().json(), json!({ "parent_id": null }));
}

#[tokio::test]
async fn trash_and_untrash_use_delete_and_untrash() {
    let fake = FakeInstance::start(|request| {
        if request.method == "DELETE" {
            FakeResponse::status(204)
        } else {
            FakeResponse::json(200, &document_json())
        }
    })
    .await;
    fake.drive().trash(&document_id(DOC)).await.unwrap();
    assert_eq!(fake.last().method, "DELETE");
    fake.drive().untrash(&document_id(DOC)).await.unwrap();
    assert_eq!(
        fake.last().path(),
        format!("/api/v1/documents/{DOC}/untrash")
    );
}

#[tokio::test]
async fn a_transfer_names_the_new_owner() {
    let fake = FakeInstance::start(|_| FakeResponse::json(200, &document_json())).await;
    fake.drive()
        .transfer(&document_id(DOC), &UserId::new("user-2"))
        .await
        .unwrap();
    assert_eq!(fake.last().json(), json!({ "transfer_to": "user-2" }));
}

#[tokio::test]
async fn a_restore_is_one_restore_edit_based_on_the_head() {
    let fake =
        FakeInstance::start(|_| FakeResponse::json(200, &json!({ "revision": { "id": REV2 } })))
            .await;
    let restored = fake
        .drive()
        .restore(
            &document_id(DOC),
            &revision_id(REV),
            Some(&revision_id(REV2)),
            None,
        )
        .await;
    let sent = fake.last();
    assert_eq!(sent.path(), format!("/api/v1/documents/{DOC}/edits"));
    let body = sent.json();
    assert_eq!(
        body["ops"],
        json!([{ "op": "restore", "revision_id": REV }])
    );
    assert_eq!(body["base_revision"], REV2);
    assert!(!matches!(restored, Ok(EditOutcome::Proposed(_))));
}

#[tokio::test]
async fn a_public_link_answers_its_token_once() {
    let link = json!({
        "id": LINK, "document_id": DOC, "has_password": true,
        "expires_at": "2026-12-08T00:00:00Z", "revoked_at": null, "created_by": "user-1",
        "created_at": "2026-12-01T00:00:00Z", "open_count": 0, "last_opened_at": null
    });
    let made = json!({ "link": link, "token": "tok", "path": "/api/public/documents/links/tok" });
    let fake = FakeInstance::start(move |request| match request.method.as_str() {
        "POST" => FakeResponse::json(201, &made),
        "DELETE" => FakeResponse::status(204),
        _ => FakeResponse::json(200, &json!({ "links": [made["link"].clone()] })),
    })
    .await;
    let request = PublicLinkRequest {
        password: Some("pw".to_owned()),
        days: Some(7),
    };
    let created = fake
        .drive()
        .create_public_link(&document_id(DOC), &request)
        .await
        .unwrap();
    assert_eq!(created.token, "tok");
    assert_eq!(fake.last().json(), json!({ "password": "pw", "days": 7 }));
    assert_eq!(
        fake.drive()
            .public_links(&document_id(DOC))
            .await
            .unwrap()
            .len(),
        1
    );
    fake.drive()
        .revoke_public_link(&document_id(DOC), &PublicLinkId::new(LINK))
        .await
        .unwrap();
    assert_eq!(
        fake.last().path(),
        format!("/api/v1/documents/{DOC}/public-links/{LINK}")
    );
}

#[tokio::test]
async fn an_invite_carries_its_email_and_level() {
    let invite = json!({
        "id": INVITE, "document_id": DOC, "email": "a@example.com", "level": "comment",
        "invited_by": "user-1", "created_at": "2026-12-01T00:00:00Z",
        "expires_at": "2026-12-15T00:00:00Z"
    });
    let made = json!({ "invite": invite, "token": "inv", "path": "/x/inv" });
    let fake = FakeInstance::start(move |request| match request.method.as_str() {
        "POST" => FakeResponse::json(201, &made),
        "DELETE" => FakeResponse::status(204),
        _ => FakeResponse::json(200, &json!({ "invites": [made["invite"].clone()] })),
    })
    .await;
    let request = InviteRequest {
        email: "a@example.com".to_owned(),
        level: AccessLevel::Comment,
        days: None,
    };
    let created = fake
        .drive()
        .create_invite(&document_id(DOC), &request)
        .await
        .unwrap();
    assert_eq!(created.invite.level, AccessLevel::Comment);
    assert_eq!(
        fake.last().json(),
        json!({ "email": "a@example.com", "level": "comment" })
    );
    assert_eq!(
        fake.drive().invites(&document_id(DOC)).await.unwrap().len(),
        1
    );
    fake.drive()
        .revoke_invite(&document_id(DOC), &DocumentInviteId::new(INVITE))
        .await
        .unwrap();
    assert_eq!(fake.last().method, "DELETE");
}

#[tokio::test]
async fn people_are_found_by_query_or_named_by_id() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(
            200,
            &json!({ "people": [{ "user_id": "user-2", "name": "Ann" }] }),
        )
    })
    .await;
    let found = fake
        .drive()
        .find_people("an", Some(5), Some(&document_id(DOC)))
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    let query = query_of(&fake.last());
    assert!(query.contains("query=an"));
    assert!(query.contains("limit=5"));
    assert!(query.contains(&format!("document_id={DOC}")));
    let named = fake
        .drive()
        .people(&[UserId::new("user-2"), UserId::new("user-3")], None)
        .await
        .unwrap();
    assert_eq!(named.len(), 1);
    assert!(query_of(&fake.last()).contains("ids=user-2%2Cuser-3"));
    let requests = fake.requests().len();
    assert!(fake.drive().people(&[], None).await.unwrap().is_empty());
    assert_eq!(fake.requests().len(), requests);
}

#[tokio::test]
async fn a_reply_names_its_parent_and_a_comment_reopens() {
    let fake = FakeInstance::start(|request| {
        let status = if request.path().ends_with("/reopen") {
            200
        } else {
            201
        };
        FakeResponse::json(status, &comment_json())
    })
    .await;
    let parent = DocumentCommentId::new(COMMENT);
    let _reply = fake
        .drive()
        .reply(&document_id(DOC), &parent, "yes", None)
        .await;
    assert_eq!(
        fake.last().json(),
        json!({ "body": "yes", "parent_id": COMMENT })
    );
    let _reopened = fake
        .drive()
        .reopen_comment(&document_id(DOC), &parent)
        .await;
    assert_eq!(
        fake.last().path(),
        format!("/api/v1/documents/{DOC}/comments/{COMMENT}/reopen")
    );
}

#[tokio::test]
async fn a_conversation_lists_the_documents_it_touched() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(200, &json!({ "documents": [], "next_cursor": null }))
    })
    .await;
    let context = ContextId::try_new(CONTEXT).unwrap();
    fake.drive()
        .conversation_documents(&context, Some("c1"))
        .await
        .unwrap();
    let query = query_of(&fake.last());
    assert!(query.contains("scope=context"));
    assert!(query.contains(&format!("context_id={CONTEXT}")));
    assert!(query.contains("cursor=c1"));
}
