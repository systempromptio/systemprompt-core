//! Scenario 19: a document read with its comment thread, and a comment
//! added to it.

use systemprompt_harness::client::core::Phase;
use systemprompt_harness::client::documents::{
    Document, DocumentAction, DocumentList, DocumentListAction,
};
use systemprompt_models::documents::client::CommentRequest;
use systemprompt_scripted_instance::{DocumentScript, ScriptedInstance, TestUser};

use crate::fixture::{document, signed_in};

#[tokio::test]
async fn scenario_19_a_document_is_read_with_its_comments() {
    let detail = document(&TestUser::default().user_id);
    let id = detail.document.id.clone();
    let instance = ScriptedInstance::builder()
        .document("notes/plan.md", b"# Plan".to_vec())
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
    assert_eq!(list.state().documents.len(), 1);
    assert_eq!(read.detail, Some(detail));
    assert!(read.comments.is_empty());
    assert_eq!(commented.comments.len(), 1);
    assert_eq!(commented.comments[0].body, "Is this the first step?");
    assert_eq!(instance.document_comments(id.as_str()).len(), 1);
}
