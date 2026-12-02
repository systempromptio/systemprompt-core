//! The answers a card sends back: a declined request tells the tool nothing
//! changed.

use systemprompt_routines::model::{ChatRequest, ChatRequestId, ChatRequestKind, ChatSessionId};
use systemprompt_routines::proposals::{ProposalDesk, cancelled_text, deleted_text};

use crate::fixtures::TestResult;

#[tokio::test]
async fn a_declined_request_answers_with_its_cancelled_text() -> TestResult {
    let desk = ProposalDesk::new();
    let request = ChatRequest {
        id: ChatRequestId::try_new("call-1")?,
        session: ChatSessionId::try_new("ses-1")?,
        kind: ChatRequestKind::Delete,
        proposal: None,
        routine: Some(Some("r".to_owned())),
        changes: None,
        settings: None,
    };
    let waiting = desk.clone();
    let asked = tokio::spawn(async move { waiting.ask(request).await });
    while desk.pending().requests.is_empty() {
        tokio::task::yield_now().await;
    }
    let accepted = desk.decline(ChatRequestId::try_new("call-1")?, ChatRequestKind::Delete);
    assert!(accepted.accepted);
    let answer = asked.await??;
    assert!(answer.error);
    assert_eq!(answer.text, cancelled_text(ChatRequestKind::Delete));
    assert!(deleted_text("\"Digest\"").starts_with("Deleted \"Digest\"."));
    Ok(())
}
