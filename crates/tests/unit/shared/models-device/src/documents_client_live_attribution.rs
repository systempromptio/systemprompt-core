use serde_json::json;
use systemprompt_identifiers::AgentName;
use systemprompt_models::documents::client::DocumentLiveEvent;
use systemprompt_models::documents::{
    DocumentAccessRequestedEvent, DocumentCommentCreatedEvent, DocumentEventName,
    DocumentProposalEvent,
};

const DOC: &str = "6f1c2b8e-1d2a-4c3b-9e8f-0a1b2c3d4e5f";
const REV: &str = "11111111-2222-4333-8444-555555555555";
const PROPOSAL: &str = "22222222-3333-4444-8555-666666666666";
const USER: &str = "1ecce4e3-bc87-441d-b374-ea29bab88da8";
const COMMENT: &str = "44444444-5555-4666-8777-888888888888";
const REQUEST: &str = "55555555-6666-4777-8888-999999999999";
const GRANTEE: &str = "2ecce4e3-bc87-441d-b374-ea29bab88da9";

fn proposal_event(status: &str, landed: Option<&str>) -> String {
    json!({
        "document_id": DOC, "proposal_id": PROPOSAL, "status": status, "proposer_id": USER,
        "base_revision_id": REV, "proposed_revision_id": REV, "landed_revision_id": landed
    })
    .to_string()
}

const AGENT: &str = "writer";

fn with_agent(mut payload: serde_json::Value, agent: Option<&str>) -> String {
    if let (Some(agent), Some(map)) = (agent, payload.as_object_mut()) {
        map.insert("via_agent".to_owned(), json!(agent));
    }
    payload.to_string()
}

fn attributed_frames(agent: Option<&str>) -> Vec<DocumentLiveEvent> {
    let opened = json!({
        "document_id": DOC, "proposal_id": PROPOSAL, "status": "open", "proposer_id": USER,
        "base_revision_id": REV, "proposed_revision_id": REV
    });
    let created =
        json!({"document_id": DOC, "comment_id": COMMENT, "node_id": "n1", "author_id": USER});
    let shared = json!({
        "document_id": DOC, "document_name": "Plan", "recipient_user_id": GRANTEE,
        "subject_kind": "user", "subject_value": GRANTEE, "level": "edit", "by": USER,
        "shared_by": "Ada", "v": 1
    });
    let requested = json!({
        "document_id": DOC, "document_name": "Plan", "request_id": REQUEST,
        "requester_user_id": USER, "requester_display": "Ada", "level": "view"
    });
    [
        ("document.proposal.opened", opened),
        ("document.comment.created", created),
        ("document.shared", shared),
        ("document.access_requested", requested),
    ]
    .into_iter()
    .map(|(name, payload)| DocumentLiveEvent::decode(name, &with_agent(payload, agent)))
    .collect()
}

#[test]
fn attributed_frames_keep_the_agent_they_came_through() {
    for event in attributed_frames(Some(AGENT)) {
        assert_ne!(event, DocumentLiveEvent::Other);
        assert_eq!(
            event.via_agent().map(ToString::to_string),
            Some(AGENT.to_owned()),
            "{event:?}"
        );
        assert_eq!(
            event.actor().map(ToString::to_string),
            Some(USER.to_owned()),
            "{event:?}"
        );
    }
}

#[test]
fn frames_without_an_agent_decode_with_none() {
    for event in attributed_frames(None) {
        assert_ne!(event, DocumentLiveEvent::Other);
        assert!(event.via_agent().is_none(), "{event:?}");
        assert_eq!(
            event.actor().map(ToString::to_string),
            Some(USER.to_owned()),
            "{event:?}"
        );
    }
}

#[test]
fn an_opened_proposal_names_its_proposer() {
    let opened = DocumentLiveEvent::decode(
        DocumentEventName::ProposalOpened.as_str(),
        &proposal_event("open", None),
    );
    let DocumentLiveEvent::ProposalOpened {
        actor, via_agent, ..
    } = &opened
    else {
        panic!("expected an opened proposal, got {opened:?}");
    };
    assert_eq!(actor.to_string(), USER);
    assert!(via_agent.is_none());
}

#[test]
fn payloads_omit_via_agent_when_absent() {
    let created: DocumentCommentCreatedEvent = serde_json::from_value(
        json!({"document_id": DOC, "comment_id": COMMENT, "node_id": "n1", "author_id": USER}),
    )
    .expect("comment payload");
    let proposal: DocumentProposalEvent =
        serde_json::from_str(&proposal_event("open", None)).expect("proposal payload");
    let requested: DocumentAccessRequestedEvent = serde_json::from_value(json!({
        "document_id": DOC, "document_name": "Plan", "request_id": REQUEST,
        "requester_user_id": USER, "requester_display": "Ada", "level": "view"
    }))
    .expect("request payload");
    for value in [
        serde_json::to_value(&created),
        serde_json::to_value(&proposal),
        serde_json::to_value(&requested),
    ] {
        let value = value.expect("payload json");
        assert!(value.get("via_agent").is_none(), "{value}");
    }
    let named = DocumentCommentCreatedEvent {
        via_agent: Some(AgentName::new(AGENT)),
        ..created
    };
    assert_eq!(
        serde_json::to_value(&named).expect("payload json")["via_agent"],
        json!(AGENT)
    );
}
