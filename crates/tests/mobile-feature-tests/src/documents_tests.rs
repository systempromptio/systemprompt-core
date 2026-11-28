//! Documents: the list matched by name, one document with its comment
//! thread, and a comment added once.

use chrono::Utc;
use systemprompt_identifiers::{DocumentId, DocumentRevisionId};
use systemprompt_mobile::FeaturePhase;
use systemprompt_models::documents::client::{
    CommentRequest, DriveDetail, DriveDocument, DriveRevision,
};
use systemprompt_scripted_instance::{DocumentScript, ScriptedInstance, TestUser};

use crate::fixture::signed_in;

fn document() -> DriveDetail {
    let owner = TestUser::default().user_id;
    let id = DocumentId::generate();
    let head = DocumentRevisionId::generate();
    let at = Utc::now().to_rfc3339();
    DriveDetail {
        document: DriveDocument {
            id: id.clone(),
            folder_id: None,
            name: "Plan".to_owned(),
            format: "markdown".to_owned(),
            mime_type: "text/markdown".to_owned(),
            head_revision_id: head.clone(),
            template_id: None,
            owner_user_id: owner.clone(),
            created_at: at.clone(),
            updated_at: at.clone(),
            size_bytes: Some(0),
            my_access: None,
        },
        head: DriveRevision {
            id: head,
            document_id: id,
            parent_revision_id: None,
            content_sha256: String::new(),
            author_user_id: owner,
            actor_kind: "user".to_owned(),
            origin_kind: "edit".to_owned(),
            message: None,
            created_at: at,
        },
        my_access: "owner".to_owned(),
        folder_path: None,
    }
}

#[tokio::test]
async fn a_document_is_read_with_its_comments_and_commented_on() {
    let detail = document();
    let id = detail.document.id.clone();
    let instance = ScriptedInstance::builder()
        .document("notes/plan.md", b"# Plan".to_vec())
        .phone_document(DocumentScript::new(detail.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let documents = phone.app.documents().unwrap();
    let list = documents.list().unwrap();
    let opened = documents.open(id.clone()).unwrap();

    list.search(Some("PLAN".to_owned())).await.unwrap();
    opened.refresh().await.unwrap();
    let read = opened.state();
    opened
        .comment(CommentRequest {
            body: "Is this the first step?".to_owned(),
            anchor: None,
            parent_id: None,
            mention_options: Vec::new(),
        })
        .await
        .unwrap();

    assert_eq!(list.state().phase, FeaturePhase::Content);
    assert_eq!(list.state().documents.len(), 1);
    assert_eq!(read.detail, Some(detail));
    assert!(read.comments.is_empty());
    let commented = opened.state();
    assert_eq!(commented.comments.len(), 1);
    assert!(!commented.commenting);
    assert_eq!(instance.document_comments(id.as_str()).len(), 1);
}
