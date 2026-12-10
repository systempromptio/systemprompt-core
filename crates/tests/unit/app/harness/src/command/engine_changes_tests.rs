//! The changes a resumed remote role is handed: a file starting at a baseline
//! of a session and its sub-task rebuilds both in an empty store, and a role
//! handed no file, a missing one or one with no baseline rebuilds nothing.

use std::path::Path;

use systemprompt_engine::store::{Change, Store};
use systemprompt_harness::command::handed_recorded;
use systemprompt_models::session::NewSession;
use systemprompt_models::sessions::EngineChangedPayload;

fn payloads(changes: &[Change], baseline: bool) -> Vec<EngineChangedPayload> {
    changes
        .iter()
        .enumerate()
        .map(|(index, change)| EngineChangedPayload {
            change: Some(serde_json::to_value(change).unwrap()),
            baseline: baseline && index == 0,
        })
        .collect()
}

fn written(dir: &Path, payloads: &[EngineChangedPayload]) -> std::path::PathBuf {
    let path = dir.join("engine-changes.jsonl");
    std::fs::write(&path, EngineChangedPayload::encode_lines(payloads).unwrap()).unwrap();
    path
}

fn recorded_tree(source: &Store) -> Vec<Change> {
    let mut feed = source.subscribe();
    let project = source
        .ensure_project(Path::new("/work/demo"), "demo")
        .unwrap();
    let root = source
        .create_session(NewSession::new(project.id.clone(), "/work/demo"))
        .unwrap();
    let mut sub = NewSession::new(project.id, "/work/demo");
    sub.parent_id = Some(root.id);
    source.create_session(sub).unwrap();
    let mut changes = Vec::new();
    while let Ok(change) = feed.try_recv() {
        changes.push(change);
    }
    changes
}

#[test]
fn a_handed_baseline_rebuilds_the_session_and_its_sub_task() {
    let dir = tempfile::tempdir().unwrap();
    let source = Store::new();
    let changes = recorded_tree(&source);
    let path = written(dir.path(), &payloads(&changes, true));

    let recorded = handed_recorded(Some(&path)).unwrap();
    let rebuilt = Store::new();
    rebuilt.restore_recorded(recorded);

    let project = &rebuilt.list_projects().unwrap()[0];
    let roots = rebuilt.root_sessions(&project.id, true).unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(rebuilt.child_sessions(&roots[0].id).unwrap().len(), 1);
}

#[test]
fn no_file_a_missing_file_or_no_baseline_rebuilds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let changes = recorded_tree(&Store::new());
    let unflagged = written(dir.path(), &payloads(&changes, false));

    assert!(handed_recorded(None).is_err());
    assert!(handed_recorded(Some(&dir.path().join("absent.jsonl"))).is_err());
    assert!(handed_recorded(Some(&unflagged)).is_err());
}
