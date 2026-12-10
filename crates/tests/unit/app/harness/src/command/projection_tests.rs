use systemprompt_engine::run::RunStatus;
use systemprompt_engine::store::{MessageId, PartId, SessionId};
use systemprompt_harness::command::{Feed, RunEvent, SessionProjection};
use systemprompt_models::session::{
    Artifact, ArtifactBody, ArtifactId, ArtifactKind, AssistantMessage, Message, MessageWithParts,
    Part, PartBody, Usage,
};
use systemprompt_models::sessions::{ARTIFACT_BODY_CAP_BYTES, ArtifactUpdatedPayload};

const SESSION: &str = "ses_00000000000010000000000001";
const MESSAGE: &str = "msg_00000000000010000000000003";
const PART: &str = "prt_00000000000010000000000004";
const DELTAS: usize = 41;

fn session_id() -> SessionId {
    SessionId::parse(SESSION).unwrap()
}

fn message_id() -> MessageId {
    MessageId::parse(MESSAGE).unwrap()
}

fn part_id() -> PartId {
    PartId::parse(PART).unwrap()
}

fn reply() -> RunEvent {
    RunEvent::Message {
        message: Box::new(assistant()),
    }
}

fn assistant() -> Message {
    Message::Assistant(AssistantMessage {
        id: message_id(),
        session_id: session_id(),
        parent_id: MessageId::parse("msg_00000000000010000000000007").unwrap(),
        agent: "build".to_owned(),
        model: "model-a".to_owned(),
        system: false,
        error: None,
        usage: Usage::default(),
        finish: None,
        created_at: 1_700_000_000_000,
        completed_at: None,
    })
}

fn text(text: &str) -> Part {
    Part {
        id: part_id(),
        session_id: session_id(),
        message_id: message_id(),
        created_at: 1_700_000_000_001,
        updated_at: 1_700_000_000_002,
        body: PartBody::Text {
            text: text.to_owned(),
            synthetic: false,
        },
    }
}

fn whole(text_so_far: &str) -> RunEvent {
    RunEvent::Part {
        part: Box::new(text(text_so_far)),
    }
}

fn piece(index: usize) -> String {
    format!("Voilà {index} ")
}

fn written(through: usize) -> String {
    (0..=through).map(piece).collect()
}

fn delta(index: usize) -> RunEvent {
    RunEvent::PartDelta {
        session_id: session_id(),
        message_id: message_id(),
        part_id: part_id(),
        delta: piece(index),
        len: written(index).len(),
    }
}

fn idle() -> RunEvent {
    RunEvent::Status {
        session_id: session_id(),
        status: RunStatus::Idle,
    }
}

fn events(projection: &mut SessionProjection, run: &RunEvent) -> Vec<serde_json::Value> {
    projection
        .project(run)
        .iter()
        .map(|line| serde_json::to_value(line).unwrap()["event"].clone())
        .collect()
}

fn kinds(events: &[serde_json::Value]) -> Vec<String> {
    events
        .iter()
        .map(|event| event["type"].as_str().unwrap().to_owned())
        .collect()
}

fn contents(events: &[serde_json::Value]) -> Vec<String> {
    events
        .iter()
        .filter(|event| event["type"] == "TEXT_MESSAGE_CONTENT")
        .map(|event| event["delta"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn every_delta_of_a_streamed_text_part_is_projected_as_it_arrives_once() {
    let mut projection = SessionProjection::new();
    assert!(events(&mut projection, &reply()).is_empty());
    let opened = events(&mut projection, &whole(&piece(0)));
    assert_eq!(
        kinds(&opened),
        vec!["TEXT_MESSAGE_START", "TEXT_MESSAGE_CONTENT"]
    );
    let mut carried = contents(&opened);
    for index in 1..DELTAS {
        let streamed = events(&mut projection, &delta(index));
        assert_eq!(contents(&streamed), vec![piece(index)], "delta {index}");
        assert_eq!(kinds(&streamed), vec!["TEXT_MESSAGE_CONTENT"]);
        carried.extend(contents(&streamed));
    }
    let ended = events(&mut projection, &idle());
    assert_eq!(kinds(&ended), vec!["TEXT_MESSAGE_END"]);
    assert_eq!(carried.len(), DELTAS);
    assert_eq!(carried.concat(), written(DELTAS - 1));
}

#[test]
fn a_whole_read_after_a_lag_and_the_deltas_queued_behind_it_project_each_byte_once() {
    let mut projection = SessionProjection::new();
    let mut carried = Vec::new();
    events(&mut projection, &reply());
    carried.extend(contents(&events(&mut projection, &whole(&piece(0)))));
    for index in 1..=10 {
        carried.extend(contents(&events(&mut projection, &delta(index))));
    }
    let lagged = RunEvent::Lagged {
        feed: Feed::Store,
        missed: 4,
    };
    assert!(events(&mut projection, &lagged).is_empty());
    assert!(projection.unsettled_text(&text("")));
    let read = events(&mut projection, &whole(&written(15)));
    assert_eq!(
        contents(&read),
        vec![written(15)[written(10).len()..].to_owned()]
    );
    carried.extend(contents(&read));
    for index in 13..=15 {
        assert!(
            events(&mut projection, &delta(index)).is_empty(),
            "delta {index} is held by the read"
        );
    }
    for index in 16..DELTAS {
        carried.extend(contents(&events(&mut projection, &delta(index))));
    }
    assert_eq!(
        kinds(&events(&mut projection, &idle())),
        vec!["TEXT_MESSAGE_END"]
    );
    assert_eq!(carried.concat(), written(DELTAS - 1));
}

#[test]
fn a_delta_straddling_the_text_already_read_yields_only_its_rest() {
    let mut projection = SessionProjection::new();
    events(&mut projection, &reply());
    events(&mut projection, &whole(&piece(0)));
    let partial = written(1);
    let partial = &partial[..partial.len() - 2];
    let read = events(&mut projection, &whole(partial));
    assert_eq!(
        contents(&read),
        vec![piece(1)[..piece(1).len() - 2].to_owned()]
    );
    let rest = events(&mut projection, &delta(1));
    assert_eq!(contents(&rest), vec!["1 ".to_owned()]);
}

#[test]
fn a_part_closed_before_its_pending_deltas_never_reopens_or_repeats() {
    let mut projection = SessionProjection::new();
    events(&mut projection, &reply());
    let mut carried = contents(&events(&mut projection, &whole(&piece(0))));
    for index in 1..5 {
        carried.extend(contents(&events(&mut projection, &delta(index))));
    }
    assert_eq!(
        kinds(&events(&mut projection, &idle())),
        vec!["TEXT_MESSAGE_END"]
    );
    assert!(!projection.unsettled_text(&text("")));
    assert!(events(&mut projection, &delta(5)).is_empty());
    assert!(events(&mut projection, &whole(&written(5))).is_empty());
    assert!(events(&mut projection, &idle()).is_empty());
    assert_eq!(carried.concat(), written(4));
}

#[test]
fn a_delta_for_a_part_never_opened_as_assistant_text_is_not_projected() {
    let mut projection = SessionProjection::new();
    assert!(events(&mut projection, &delta(1)).is_empty());
    assert!(!projection.unsettled_text(&text("")));
    assert!(events(&mut projection, &idle()).is_empty());
}

fn stored(text_so_far: &str, created_at: i64) -> Vec<MessageWithParts> {
    vec![MessageWithParts {
        message: assistant(),
        parts: vec![Part {
            created_at,
            ..text(text_so_far)
        }],
    }]
}

#[test]
fn a_part_whose_creation_and_message_one_lag_dropped_is_opened_and_projected_once() {
    let mut projection = SessionProjection::new();
    assert!(events(&mut projection, &delta(3)).is_empty());
    let recovered: Vec<serde_json::Value> = projection
        .recover(&stored(&written(5), i64::MAX))
        .iter()
        .map(|line| serde_json::to_value(line).unwrap()["event"].clone())
        .collect();
    assert_eq!(
        kinds(&recovered),
        vec!["TEXT_MESSAGE_START", "TEXT_MESSAGE_CONTENT"]
    );
    assert_eq!(contents(&recovered), vec![written(5)]);
    assert!(
        projection
            .recover(&stored(&written(5), i64::MAX))
            .is_empty()
    );
    for index in 4..=5 {
        assert!(events(&mut projection, &delta(index)).is_empty());
    }
    assert_eq!(
        contents(&events(&mut projection, &delta(6))),
        vec![piece(6)]
    );
    assert_eq!(
        kinds(&events(&mut projection, &idle())),
        vec!["TEXT_MESSAGE_END"]
    );
    assert!(
        projection
            .recover(&stored(&written(6), i64::MAX))
            .is_empty()
    );
}

#[test]
fn a_part_written_before_the_projection_opened_is_not_recovered() {
    let mut projection = SessionProjection::new();
    assert!(
        projection
            .recover(&stored(&written(5), 1_700_000_000_001))
            .is_empty()
    );
    assert!(events(&mut projection, &delta(6)).is_empty());
}

#[test]
fn an_idle_read_after_both_feeds_lagged_sends_the_rest_and_one_end() {
    let mut projection = SessionProjection::new();
    events(&mut projection, &reply());
    let mut carried = contents(&events(&mut projection, &whole(&piece(0))));
    for index in 1..=10 {
        carried.extend(contents(&events(&mut projection, &delta(index))));
    }
    let recovered: Vec<serde_json::Value> = projection
        .recover(&stored(&written(DELTAS - 1), 1_700_000_000_001))
        .iter()
        .map(|line| serde_json::to_value(line).unwrap()["event"].clone())
        .collect();
    assert_eq!(kinds(&recovered), vec!["TEXT_MESSAGE_CONTENT"]);
    carried.extend(contents(&recovered));
    assert_eq!(
        kinds(&events(&mut projection, &idle())),
        vec!["TEXT_MESSAGE_END"]
    );
    assert!(events(&mut projection, &idle()).is_empty());
    assert!(events(&mut projection, &delta(DELTAS - 1)).is_empty());
    assert!(
        projection
            .recover(&stored(&written(DELTAS - 1), 1_700_000_000_001))
            .is_empty()
    );
    assert_eq!(carried.concat(), written(DELTAS - 1));
}

fn artifact(markdown: &str) -> Artifact {
    Artifact {
        id: ArtifactId::new("art-1"),
        session_id: session_id(),
        message_id: Some(message_id()),
        title: "Notes".to_owned(),
        version: 2,
        body: ArtifactBody::Text {
            markdown: markdown.to_owned(),
        },
        created: 1_700_000_000_001,
        updated: 1_700_000_000_002,
    }
}

fn artifact_part() -> RunEvent {
    RunEvent::Part {
        part: Box::new(Part {
            id: part_id(),
            session_id: session_id(),
            message_id: message_id(),
            created_at: 1_700_000_000_001,
            updated_at: 1_700_000_000_002,
            body: PartBody::Artifact {
                artifact_id: ArtifactId::new("art-1"),
                kind: ArtifactKind::Text,
                title: "Notes".to_owned(),
                version: 2,
            },
        }),
    }
}

fn lines(projection: &mut SessionProjection, run: &RunEvent) -> Vec<String> {
    projection
        .project(run)
        .iter()
        .map(|line| serde_json::to_string(line).unwrap())
        .collect()
}

#[test]
fn a_stored_artifact_is_projected_once_with_its_body() {
    let mut projection = SessionProjection::new();
    let written = RunEvent::Artifact {
        artifact: Box::new(artifact("# Plan")),
    };
    let first = lines(&mut projection, &written);
    assert_eq!(first.len(), 2);
    assert!(first[0].contains("artifact_updated"));
    assert!(first[1].contains("references_recorded"));
    assert!(first[0].contains("\"body\""));
    assert!(first[0].contains("# Plan"));
    assert!(lines(&mut projection, &written).is_empty());
    assert!(lines(&mut projection, &artifact_part()).is_empty());
}

#[test]
fn a_body_follows_a_reference_already_projected_from_its_part() {
    let mut projection = SessionProjection::new();
    let reference = lines(&mut projection, &artifact_part());
    assert_eq!(reference.len(), 2);
    assert!(reference[1].contains("references_recorded"));
    assert!(!reference[0].contains("\"body\""));
    let written = lines(
        &mut projection,
        &RunEvent::Artifact {
            artifact: Box::new(artifact("# Plan")),
        },
    );
    assert_eq!(written.len(), 1);
    assert!(written[0].contains("# Plan"));
}

#[test]
fn a_body_over_the_cap_is_left_out() {
    let mut projection = SessionProjection::new();
    let large = "x".repeat(ARTIFACT_BODY_CAP_BYTES + 1);
    let written = lines(
        &mut projection,
        &RunEvent::Artifact {
            artifact: Box::new(artifact(&large)),
        },
    );
    assert_eq!(written.len(), 2);
    assert!(written[0].contains("artifact_updated"));
    assert!(!written[0].contains("\"body\""));
}

#[test]
fn the_payload_caps_a_body_and_reads_without_one() {
    let small = ArtifactBody::Text {
        markdown: "hi".to_owned(),
    };
    let capped = ArtifactUpdatedPayload::capped_body(&small).expect("within the cap");
    assert_eq!(
        serde_json::from_value::<ArtifactBody>(capped).unwrap(),
        small
    );
    let large = ArtifactBody::Text {
        markdown: "x".repeat(ARTIFACT_BODY_CAP_BYTES),
    };
    assert!(ArtifactUpdatedPayload::capped_body(&large).is_none());
    let older: ArtifactUpdatedPayload = serde_json::from_str(
        r#"{"artifact_id":"art-1","kind":"text","title":"Notes","version":2}"#,
    )
    .unwrap();
    assert_eq!(older.body, None);
    let encoded = serde_json::to_string(&older).unwrap();
    assert!(!encoded.contains("body"));
}

#[test]
fn an_artifact_payload_reads_past_a_field_it_does_not_know() {
    let later: ArtifactUpdatedPayload = serde_json::from_str(
        r#"{"artifact_id":"art-1","kind":"text","title":"Notes","version":3,"body":{"type":"text","markdown":"hi"},"thumbnail":"later"}"#,
    )
    .unwrap();
    assert_eq!(later.version, 3);
    assert!(later.body.is_some());
}

fn recorded(events: &[serde_json::Value]) -> Vec<serde_json::Value> {
    events
        .iter()
        .filter(|event| event["name"] == "references_recorded")
        .map(|event| event["value"].clone())
        .collect()
}

#[test]
fn an_artifact_version_is_recorded_as_a_reference_the_first_time_it_is_seen() {
    let mut projection = SessionProjection::new();
    let seen = recorded(&events(&mut projection, &artifact_part()));
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0]["references"],
        serde_json::json!([{
            "kind": "artifact",
            "id": "art-1",
            "title": "Notes",
            "relation": "changed",
        }])
    );
    let written = RunEvent::Artifact {
        artifact: Box::new(artifact("# Plan")),
    };
    assert!(recorded(&events(&mut projection, &written)).is_empty());
}

fn finished_tool(metadata: serde_json::Value) -> RunEvent {
    let serde_json::Value::Object(metadata) = metadata else {
        panic!("step metadata is an object");
    };
    RunEvent::Part {
        part: Box::new(Part {
            id: part_id(),
            session_id: session_id(),
            message_id: message_id(),
            created_at: 1_700_000_000_001,
            updated_at: 1_700_000_000_002,
            body: PartBody::Tool {
                call_id: systemprompt_engine::store::CallId::try_new("call-1").unwrap(),
                tool: "crm_contact_update".to_owned(),
                state: Box::new(systemprompt_models::session::ToolState::Completed {
                    input: serde_json::json!({}),
                    output: "done".to_owned(),
                    title: "Update".to_owned(),
                    metadata,
                    attachments: Vec::new(),
                    started: 1,
                    ended: 2,
                }),
            },
        }),
    }
}

#[test]
fn what_a_finished_tool_declared_is_recorded_once_under_its_call() {
    let mut projection = SessionProjection::new();
    let tool = finished_tool(serde_json::json!({
        "references": [
            {"kind": "crm_contact", "id": "c-1", "title": "Ada", "relation": "changed"},
            {"kind": "Not A Kind", "id": "x"},
            {"kind": "document", "id": "d-1"},
        ],
    }));
    let seen = recorded(&events(&mut projection, &tool));
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["tool_call_id"], "call-1");
    assert_eq!(
        seen[0]["references"],
        serde_json::json!([
            {"kind": "crm_contact", "id": "c-1", "title": "Ada", "relation": "changed"},
            {"kind": "document", "id": "d-1", "title": "", "relation": "read"},
        ])
    );
    assert!(events(&mut projection, &tool).is_empty());
}

#[test]
fn a_tool_that_declares_nothing_records_no_references() {
    let mut projection = SessionProjection::new();
    let tool = finished_tool(
        serde_json::json!({"structured": {"references": [{"kind": "document", "id": "d-1"}]}}),
    );
    assert!(recorded(&events(&mut projection, &tool)).is_empty());
}
