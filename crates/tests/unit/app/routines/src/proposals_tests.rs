//! Proposals from a conversation: a change applied and shown field by field,
//! the desk a request waits on, and the tools that build the requests.

use std::collections::HashSet;
use std::time::Duration;

use serde_json::json;
use systemprompt_routines::model::{
    ChatChanges, ChatProposal, ChatRepeat, ChatRequestId, ChatRequestKind, ChatSessionId,
};
use systemprompt_routines::proposals::{
    DeskEvent, ProposalDesk, ProposalField, TOOL_SPECS, apply, diff, request_of, routine_tools,
    settle,
};

fn proposal() -> ChatProposal {
    serde_json::from_value(json!({
        "name": "Daily cluster check",
        "repeat": "daily",
        "time": "08:00",
        "instructions": "Check the pods",
        "check": "test -f ~/.kube/config",
        "repository": "https://git.example/ops.git",
        "branch": "main",
        "repositoryCredential": "ops-token",
        "where": "farm"
    }))
    .expect("a proposal")
}

fn changes(value: serde_json::Value) -> ChatChanges {
    serde_json::from_value(value).expect("changes")
}

fn request_id(id: &str) -> ChatRequestId {
    ChatRequestId::try_new(id).expect("an id")
}

fn session() -> ChatSessionId {
    ChatSessionId::try_new("ses-1").expect("a session")
}

#[test]
fn a_rename_changes_only_the_name() {
    let rows = diff(&proposal(), &changes(json!({ "name": "Morning check" }))).expect("a diff");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].field, ProposalField::Name);
    assert_eq!(rows[0].before.as_deref(), Some("Daily cluster check"));
    assert_eq!(rows[0].after.as_deref(), Some("Morning check"));
}

#[test]
fn a_new_trigger_replaces_the_old_one() {
    let once = apply(&proposal(), &changes(json!({ "once": "in 10 minutes" }))).expect("applied");
    assert_eq!(once.repeat, ChatRepeat::Manual);
    assert_eq!(once.once, Some(Some("in 10 minutes".to_owned())));
    let weekly =
        apply(&once, &changes(json!({ "repeat": "weekly", "days": [1] }))).expect("applied");
    assert_eq!(weekly.repeat, ChatRepeat::Weekly);
    assert_eq!(weekly.once, None);
}

#[test]
fn an_empty_value_takes_a_field_away() {
    let next = apply(
        &proposal(),
        &changes(json!({ "check": "", "repository": "" })),
    )
    .expect("applied");
    assert_eq!(next.check, None);
    assert_eq!(next.repository, None);
    assert_eq!(next.branch, None);
    assert_eq!(next.repository_credential, None);
    let fields: HashSet<ProposalField> = diff(&proposal(), &changes(json!({ "check": "" })))
        .expect("a diff")
        .into_iter()
        .map(|row| row.field)
        .collect();
    assert_eq!(fields, HashSet::from([ProposalField::Check]));
}

#[tokio::test]
async fn a_request_waits_for_the_person_and_is_answered_once() {
    let desk = ProposalDesk::new();
    let mut events = desk.subscribe();
    let request = request_of(
        ChatRequestKind::Propose,
        request_id("call-1"),
        session(),
        serde_json::to_value(proposal()).expect("encoded"),
    )
    .expect("a request");
    let waiting = tokio::spawn({
        let desk = desk.clone();
        async move { desk.ask(request).await }
    });
    let shown = events.recv().await.expect("an event");
    assert!(
        matches!(shown, DeskEvent::Request(ref request) if request.kind == ChatRequestKind::Propose)
    );
    assert_eq!(desk.pending().requests.len(), 1);
    assert!(desk.accept(request_id("call-1"), "Scheduled.").accepted);
    let answer = waiting.await.expect("joined").expect("answered");
    assert_eq!((answer.text.as_str(), answer.error), ("Scheduled.", false));
    assert!(!desk.reject(request_id("call-1"), "late").accepted);
    assert!(desk.pending().requests.is_empty());
}

#[tokio::test]
async fn a_wait_given_up_withdraws_its_card() {
    let desk = ProposalDesk::new();
    let mut events = desk.subscribe();
    let request = request_of(
        ChatRequestKind::Delete,
        request_id("call-2"),
        session(),
        json!({ "id": "farm:9" }),
    )
    .expect("a request");
    assert!(
        tokio::time::timeout(Duration::from_millis(20), desk.ask(request))
            .await
            .is_err()
    );
    assert!(matches!(
        events.recv().await.expect("shown"),
        DeskEvent::Request(_)
    ));
    assert!(
        matches!(events.recv().await.expect("withdrawn"), DeskEvent::Withdraw(ref gone) if gone.id == request_id("call-2"))
    );
    assert!(desk.pending().requests.is_empty());
}

#[tokio::test]
async fn settle_hands_the_person_answer_to_the_agent() {
    let desk = ProposalDesk::new();
    let request = request_of(
        ChatRequestKind::Run,
        request_id("call-3"),
        session(),
        json!({ "id": "local:1" }),
    )
    .expect("a request");
    let answering = tokio::spawn({
        let desk = desk.clone();
        async move {
            let mut events = desk.subscribe();
            while desk.pending().requests.is_empty() {
                // Why: discard-ok: the event only wakes the loop; pending is what it reads.
                let _woke = tokio::time::timeout(Duration::from_millis(5), events.recv()).await;
            }
            desk.reject(request_id("call-3"), "Cancelled by the user.")
        }
    });
    let answer = settle(&desk, request, true).await;
    assert!(answering.await.expect("joined").accepted);
    assert!(answer.error);
}

#[test]
fn an_update_names_its_task_and_carries_only_the_changes() {
    let request = request_of(
        ChatRequestKind::Update,
        request_id("call-4"),
        session(),
        json!({ "id": "local:3f2a", "name": "Renamed" }),
    )
    .expect("a request");
    assert_eq!(request.routine, Some(Some("local:3f2a".to_owned())));
    let changes = request.changes.flatten().expect("changes");
    assert_eq!(changes.name, Some(Some("Renamed".to_owned())));
    assert_eq!(changes.time, None);
    assert!(
        request_of(
            ChatRequestKind::Update,
            request_id("call-5"),
            session(),
            json!({ "name": "x" })
        )
        .is_err()
    );
}

#[test]
fn every_tool_has_its_own_name_and_an_object_schema() {
    let tools = routine_tools(&ProposalDesk::new());
    assert_eq!(tools.len(), TOOL_SPECS.len());
    let names: HashSet<String> = tools.iter().map(|tool| tool.name().to_owned()).collect();
    assert_eq!(names.len(), tools.len());
    for tool in &tools {
        assert_eq!(tool.schema()["type"], "object");
        assert!(tool.description().contains("scheduled task"));
    }
}
