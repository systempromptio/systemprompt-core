//! Scenario 19: a document read with its comment thread, and a comment
//! added to it; and the list opened into a folder and paged, the body read
//! as its outline, and the people shown named.

use systemprompt_harness::client::core::{Fault, Phase};
use systemprompt_harness::client::documents::{
    BodyNode, CommentChange, Document, DocumentAction, DocumentList, DocumentListAction,
};
use systemprompt_identifiers::{DocumentCommentId, DocumentFolderId, DocumentRevisionId, UserId};
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveFolder, DriveOutline, DrivePerson,
};
use systemprompt_scripted_instance::{DocumentScript, ScriptedInstance, TestUser};

use crate::fixture::{document, signed_in};

fn person(user_id: &UserId, name: &str) -> DrivePerson {
    DrivePerson {
        user_id: user_id.clone(),
        name: Some(name.to_owned()),
        email: None,
        access: None,
    }
}

#[tokio::test]
async fn scenario_19_a_document_is_read_with_its_comments() {
    let detail = document(&TestUser::default().user_id);
    let id = detail.document.id.clone();
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(detail.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let list = DocumentList::new(&phone.context).unwrap();
    let opened = Document::new(&phone.context, id.clone()).unwrap();

    list.act(DocumentListAction::Search(Some("PLAN".to_owned())))
        .await;
    opened.act(DocumentAction::Refresh).await;
    let read = opened.state();
    opened
        .act(DocumentAction::Comment(CommentRequest {
            body: "Is this the first step?".to_owned(),
            anchor: None,
            parent_id: None,
            mention_options: Vec::new(),
        }))
        .await;
    let commented = opened.state();

    assert_eq!(list.state().phase, Phase::Content);
    assert_eq!(list.state().documents, vec![detail.document.clone()]);
    assert_eq!(read.detail, Some(detail));
    assert!(read.comments.is_empty());
    assert_eq!(commented.comments.len(), 1);
    assert_eq!(commented.comments[0].body, "Is this the first step?");
    assert_eq!(instance.document_comments(id.as_str()).len(), 1);
}

#[tokio::test]
async fn the_list_opens_a_folder_pages_and_names_the_owners() {
    let owner = TestUser::default().user_id;
    let folder_id = DocumentFolderId::generate();
    let mut builder = ScriptedInstance::builder()
        .document_folder(DriveFolder {
            id: folder_id.clone(),
            parent_id: None,
            name: "Plans".to_owned(),
            owner_user_id: owner.clone(),
            agent_edit_policy: None,
            created_at: "2026-11-30T00:00:00Z".to_owned(),
            updated_at: "2026-11-30T00:00:00Z".to_owned(),
        })
        .person(person(&owner, "Scripted User"));
    for _ in 0..30 {
        builder = builder.phone_document(DocumentScript::new(document(&owner)));
    }
    let mut inside = document(&owner);
    inside.document.folder_id = Some(folder_id.clone());
    let instance = builder
        .phone_document(DocumentScript::new(inside.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let list = DocumentList::new(&phone.context).unwrap();

    list.act(DocumentListAction::Refresh).await;
    let first = list.state();
    list.act(DocumentListAction::NextPage).await;
    let paged = list.state();
    list.act(DocumentListAction::OpenFolder(Some(folder_id.clone())))
        .await;
    let opened = list.state();
    list.act(DocumentListAction::OpenFolder(None)).await;

    assert_eq!(first.folders.len(), 1);
    assert_eq!(first.documents.len(), 25);
    assert!(first.next_cursor.is_some());
    assert_eq!(first.people, vec![person(&owner, "Scripted User")]);
    assert_eq!(first.people_fault, None);
    assert_eq!(paged.documents.len(), 30);
    assert_eq!(paged.folders.len(), 1);
    assert_eq!(paged.next_cursor, None);
    assert_eq!(opened.folder, Some(folder_id));
    assert!(opened.folders.is_empty());
    assert_eq!(opened.documents, vec![inside.document]);
    assert_eq!(list.state().folder, None);
    assert_eq!(list.state().documents.len(), 25);
}

#[tokio::test]
async fn a_document_carries_its_body_and_its_named_people() {
    let owner = TestUser::default().user_id;
    let detail = document(&owner);
    let revision = DocumentRevisionId::generate();
    let bare = document(&owner);
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(detail.clone()).outline(DriveOutline {
            revision_id: revision.clone(),
            format: "markdown".to_owned(),
            lines: vec![
                "n1:0a1b2c3d| # Plan".to_owned(),
                "n2:4e5f6a7b| First, the docs.".to_owned(),
            ],
        }))
        .phone_document(DocumentScript::new(bare.clone()))
        .person(person(&owner, "Scripted User"))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let opened = Document::new(&phone.context, detail.document.id.clone()).unwrap();
    let without = Document::new(&phone.context, bare.document.id.clone()).unwrap();

    opened.act(DocumentAction::Refresh).await;
    without.act(DocumentAction::Refresh).await;

    let read = opened.state();
    let body = read.body.unwrap();
    assert_eq!(body.revision_id, revision);
    assert_eq!(
        body.nodes,
        vec![
            BodyNode {
                node: "n1".to_owned(),
                text: "# Plan".to_owned(),
            },
            BodyNode {
                node: "n2".to_owned(),
                text: "First, the docs.".to_owned(),
            },
        ]
    );
    assert_eq!(read.body_fault, None);
    assert_eq!(read.people, vec![person(&owner, "Scripted User")]);
    let bare_read = without.state();
    assert_eq!(bare_read.phase, Phase::Content);
    assert_eq!(bare_read.body, None);
    assert!(matches!(bare_read.body_fault, Some(Fault::NotFound { .. })));
}

#[tokio::test]
async fn a_comment_is_resolved_and_reopened_and_an_unknown_one_is_a_settle_fault() {
    let owner = TestUser::default().user_id;
    let detail = document(&owner);
    let comment = DriveComment {
        id: DocumentCommentId::generate(),
        anchor: None,
        author_user_id: owner,
        author_name: None,
        body: "Check this".to_owned(),
        parent_id: None,
        created_at: "2026-11-30T00:00:00Z".to_owned(),
        resolved_at: None,
        resolved_by: None,
    };
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(detail.clone()).comment(comment.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let opened = Document::new(&phone.context, detail.document.id.clone()).unwrap();
    opened.act(DocumentAction::Refresh).await;

    opened
        .act(DocumentAction::Resolve(comment.id.clone()))
        .await;
    let resolved = opened.state();
    opened.act(DocumentAction::Reopen(comment.id.clone())).await;
    let reopened = opened.state();
    let unknown = DocumentCommentId::generate();
    opened.act(DocumentAction::Resolve(unknown.clone())).await;

    assert!(resolved.comments[0].resolved_at.is_some());
    assert!(resolved.settling.is_empty());
    assert_eq!(reopened.comments[0].resolved_at, None);
    let failed = opened.state().settle_fault.unwrap();
    assert_eq!(
        failed.change,
        CommentChange {
            comment_id: unknown,
            reopen: false,
        }
    );
    assert!(matches!(failed.fault, Fault::NotFound { .. }));
}
