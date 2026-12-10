use serde_json::json;
use systemprompt_models::sessions::{
    MAX_DECLARED_REFERENCES, ReferenceRelation, ReferencesRecordedPayload, ResourceRef,
    SessionCustomEvent, SessionReference, SessionReferences,
};

fn reference(kind: &str, id: &str, title: &str, relation: ReferenceRelation) -> SessionReference {
    SessionReference {
        kind: kind.to_owned(),
        id: id.to_owned(),
        title: title.to_owned(),
        relation,
    }
}

#[test]
fn the_fold_keeps_first_seen_order_the_strongest_relation_and_the_latest_title() {
    let mut held = SessionReferences::default();
    held.record_all([
        reference("document", "d-1", "Draft", ReferenceRelation::Attached),
        reference("crm_contact", "c-1", "Ada", ReferenceRelation::Read),
        reference("document", "d-1", "Plan", ReferenceRelation::Changed),
        reference("document", "d-1", "", ReferenceRelation::Read),
    ]);
    assert_eq!(
        held.into_vec(),
        vec![
            reference("document", "d-1", "Plan", ReferenceRelation::Changed),
            reference("crm_contact", "c-1", "Ada", ReferenceRelation::Read),
        ]
    );
}

#[test]
fn the_same_id_under_another_kind_is_another_reference() {
    let mut held = SessionReferences::default();
    held.record(reference("document", "1", "A", ReferenceRelation::Read));
    held.record(reference("artifact", "1", "B", ReferenceRelation::Made));
    assert_eq!(held.as_slice().len(), 2);
}

#[test]
fn a_declaration_defaults_to_a_read_and_drops_what_is_not_admissible() {
    let declared = json!([
        {"kind": "document", "id": "d-1", "title": "Plan"},
        {"kind": "Document", "id": "d-2"},
        {"kind": "document", "id": ""},
        {"kind": "document", "id": "d-3", "title": "line\nbreak"},
        {"kind": "document"},
        "document",
        {"kind": "page.content", "id": "content:blog/a", "relation": "made", "later": true},
    ]);
    assert_eq!(
        SessionReference::declared(Some(&declared)),
        vec![
            reference("document", "d-1", "Plan", ReferenceRelation::Read),
            reference(
                "page.content",
                "content:blog/a",
                "",
                ReferenceRelation::Made
            ),
        ]
    );
    assert!(SessionReference::declared(None).is_empty());
    assert!(SessionReference::declared(Some(&json!({"kind": "document", "id": "d-1"}))).is_empty());
}

#[test]
fn a_declaration_is_bounded() {
    let many: Vec<_> = (0..MAX_DECLARED_REFERENCES + 5)
        .map(|at| json!({"kind": "document", "id": format!("d-{at}")}))
        .collect();
    assert_eq!(
        SessionReference::declared(Some(&json!(many))).len(),
        MAX_DECLARED_REFERENCES
    );
}

#[test]
fn what_a_person_sent_beside_a_message_is_attached() {
    let context = vec![
        ResourceRef {
            kind: "document".to_owned(),
            id: "d-1".to_owned(),
            title: Some("Plan".to_owned()),
        },
        ResourceRef {
            kind: "fact".to_owned(),
            id: "f-1".to_owned(),
            title: None,
        },
    ];
    assert_eq!(
        SessionReference::attached_all(&context),
        vec![
            reference("document", "d-1", "Plan", ReferenceRelation::Attached),
            reference("fact", "f-1", "", ReferenceRelation::Attached),
        ]
    );
}

#[test]
fn the_event_is_named_references_recorded() {
    let event = SessionCustomEvent::ReferencesRecorded(ReferencesRecordedPayload {
        references: vec![reference(
            "document",
            "d-1",
            "Plan",
            ReferenceRelation::Made,
        )],
        tool_call_id: None,
    });
    assert_eq!(event.name().as_str(), "references_recorded");
    assert_eq!(
        serde_json::to_value(&event).unwrap(),
        json!({
            "name": "references_recorded",
            "value": {"references": [
                {"kind": "document", "id": "d-1", "title": "Plan", "relation": "made"},
            ]},
        })
    );
}
