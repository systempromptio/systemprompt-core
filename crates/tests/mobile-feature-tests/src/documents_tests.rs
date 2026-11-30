//! Documents: the list matched by name, opened into a folder and paged, one
//! document with its body, its named people and its comment thread, and a
//! comment added once.

use chrono::Utc;
use systemprompt_harness::client::documents::BodyNode;
use systemprompt_identifiers::{DocumentFolderId, DocumentId, DocumentRevisionId};
use systemprompt_mobile::FeaturePhase;
use systemprompt_models::documents::client::{
    CommentRequest, DriveDetail, DriveDocument, DriveFolder, DriveOutline, DrivePerson,
    DriveRevision,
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
    assert_eq!(list.state().documents, vec![detail.document.clone()]);
    assert_eq!(read.detail, Some(detail));
    assert!(read.comments.is_empty());
    let commented = opened.state();
    assert_eq!(commented.comments.len(), 1);
    assert!(!commented.commenting);
    assert_eq!(instance.document_comments(id.as_str()).len(), 1);
}

#[tokio::test]
async fn the_list_opens_a_folder_and_pages_and_a_document_shows_its_body_and_people() {
    let owner = TestUser::default().user_id;
    let folder_id = DocumentFolderId::generate();
    let mut inside = document();
    inside.document.folder_id = Some(folder_id.clone());
    let named = DrivePerson {
        user_id: owner.clone(),
        name: Some("Scripted User".to_owned()),
        email: None,
        access: None,
    };
    let mut builder = ScriptedInstance::builder()
        .document_folder(DriveFolder {
            id: folder_id.clone(),
            parent_id: None,
            name: "Plans".to_owned(),
            owner_user_id: owner,
            agent_edit_policy: None,
            created_at: "2026-11-30T00:00:00Z".to_owned(),
            updated_at: "2026-11-30T00:00:00Z".to_owned(),
        })
        .person(named.clone())
        .phone_document(DocumentScript::new(inside.clone()).outline(DriveOutline {
            revision_id: inside.head.id.clone(),
            format: "markdown".to_owned(),
            lines: vec!["n1:0a1b2c3d| # Plan".to_owned()],
        }));
    for _ in 0..26 {
        builder = builder.phone_document(DocumentScript::new(document()));
    }
    let instance = builder.start().await.unwrap();
    let phone = signed_in(&instance).await;
    let documents = phone.app.documents().unwrap();
    let list = documents.list().unwrap();
    let opened = documents.open(inside.document.id.clone()).unwrap();

    list.refresh().await.unwrap();
    let first = list.state();
    list.next_page().await.unwrap();
    let paged = list.state();
    list.open_folder(Some(folder_id.clone())).await.unwrap();
    opened.refresh().await.unwrap();

    assert!(first.has_next_page);
    assert_eq!(first.documents.len(), 25);
    assert_eq!(first.people, vec![named.clone()]);
    assert!(!paged.has_next_page);
    assert_eq!(paged.documents.len(), 26);
    let inside_folder = list.state();
    assert_eq!(inside_folder.folder, Some(folder_id));
    assert_eq!(inside_folder.documents, vec![inside.document.clone()]);
    let read = opened.state();
    assert_eq!(
        read.body.map(|body| body.nodes),
        Some(vec![BodyNode {
            node: "n1".to_owned(),
            text: "# Plan".to_owned(),
        }])
    );
    assert_eq!(read.people, vec![named]);
}
