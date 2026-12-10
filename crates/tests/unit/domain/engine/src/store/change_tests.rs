use std::collections::BTreeSet;

use serde_json::Value;
use systemprompt_engine::store::{Change, Store};
use systemprompt_models::session::{ArtifactBody, Part, PartBody, Todo, TodoPriority, TodoStatus};

use crate::store::support::{TestResult, empty_reply, session, user};

const EVERY_VARIANT: [&str; 13] = [
    "project_updated",
    "project_deleted",
    "session_created",
    "session_updated",
    "session_deleted",
    "message_updated",
    "message_removed",
    "part_updated",
    "part_removed",
    "part_delta",
    "todos_updated",
    "artifact_updated",
    "artifact_removed",
];

fn every_change(store: &Store) -> TestResult<Vec<Change>> {
    let mut feed = store.subscribe();
    let created = session(store)?;
    store.rename_project(&created.project_id, "renamed")?;
    let prompt = user(store, &created.id, "hello")?;
    let reply = empty_reply(store, &created.id)?;
    let part = Part::new(
        store.ids(),
        created.id.clone(),
        reply.clone(),
        PartBody::Text {
            text: "a".to_owned(),
            synthetic: false,
        },
    );
    store.upsert_part(&part)?;
    store.append_text(&part.id, "b")?;
    store.delete_part(&part.id)?;
    store.replace_todos(
        &created.id,
        &[Todo {
            content: "a".into(),
            status: TodoStatus::Pending,
            priority: TodoPriority::High,
        }],
    )?;
    let artifact = store.create_artifact(
        &created.id,
        Some(&reply),
        "Plan",
        ArtifactBody::Text {
            markdown: "a".to_owned(),
        },
    )?;
    store.delete_artifact(&artifact.id)?;
    store.delete_message(&prompt)?;
    store.delete_session(&created.id)?;
    store.delete_project(&created.project_id)?;
    let mut changes = Vec::new();
    while let Ok(change) = feed.try_recv() {
        changes.push(change);
    }
    Ok(changes)
}

#[test]
fn every_change_round_trips_through_its_stored_encoding() -> TestResult {
    let store = Store::open_in_memory()?;
    let changes = every_change(&store)?;
    let mut seen = BTreeSet::new();
    for change in &changes {
        let encoded = serde_json::to_value(change)?;
        let tag = encoded
            .get("change")
            .and_then(Value::as_str)
            .ok_or("a change names its variant")?
            .to_owned();
        assert!(encoded.get("row").is_some(), "{tag} carries its row");
        let decoded: Change = serde_json::from_value(encoded.clone())?;
        assert_eq!(
            serde_json::to_value(&decoded)?,
            encoded,
            "{tag} round-trips"
        );
        assert_eq!(change.is_recorded(), tag != "part_delta", "{tag} recorded");
        seen.insert(tag);
    }
    for variant in EVERY_VARIANT {
        assert!(seen.contains(variant), "{variant} was produced");
    }
    Ok(())
}
