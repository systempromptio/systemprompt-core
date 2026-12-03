//! The file the local store is kept in, a duplicate made from a routine, and
//! the task settings.

use systemprompt_routines::RoutinesError;
use systemprompt_routines::model::ChatSettings;
use systemprompt_routines::settings::TaskSettings;
use systemprompt_routines::store::{
    FileStorage, LocalEdit, OutboxOp, RoutineStorage, STORE_FILE, StoredRoutines, apply_edit,
};

use crate::fixtures::TestResult;
use crate::sync::{id, routine};

fn scratch(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("routines-store-{name}-{}", uuid_like(name.len())))
}

fn uuid_like(seed: usize) -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
        + seed as u128
}

#[test]
fn a_missing_file_reads_as_an_empty_store_and_a_save_reads_back() -> TestResult {
    let dir = scratch("roundtrip");
    let storage = FileStorage::in_dir(&dir);
    assert_eq!(storage.path(), dir.join(STORE_FILE));
    assert_eq!(storage.load()?, StoredRoutines::default());
    let mut state = StoredRoutines::default();
    apply_edit(
        &mut state,
        LocalEdit::Create {
            id: id("r")?,
            definition: routine("Digest")?,
        },
        10,
        None,
    )?;
    storage.save(&state)?;
    assert_eq!(storage.load()?, state);
    assert!(!dir.join("routines.json.next").exists());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_store_that_is_not_json_is_a_decode_error() -> TestResult {
    let dir = scratch("broken");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(STORE_FILE), "not json")?;
    let read = FileStorage::in_dir(&dir).load();
    assert!(matches!(read, Err(RoutinesError::Decode(_))));
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_duplicate_copies_the_definition_under_its_new_name() -> TestResult {
    let mut state = StoredRoutines::default();
    apply_edit(
        &mut state,
        LocalEdit::Create {
            id: id("r")?,
            definition: routine("Digest")?,
        },
        10,
        None,
    )?;
    apply_edit(
        &mut state,
        LocalEdit::Duplicate {
            from: id("r")?,
            id: id("copy")?,
            name: "Digest (copy)".to_owned(),
        },
        20,
        None,
    )?;
    let copy = state.routine(&id("copy")?).cloned();
    assert_eq!(
        copy.as_ref().map(|stored| stored.definition.name.as_str()),
        Some("Digest (copy)")
    );
    assert_eq!(copy.map(|stored| stored.updated), Some(20));
    let puts = state
        .outbox()
        .iter()
        .filter(|op| matches!(op, OutboxOp::Put { routine, .. } if routine.as_str() == "copy"))
        .count();
    assert_eq!(puts, 1);
    let missing = apply_edit(
        &mut state,
        LocalEdit::Duplicate {
            from: id("gone")?,
            id: id("other")?,
            name: "Other".to_owned(),
        },
        30,
        None,
    );
    assert!(matches!(missing, Err(RoutinesError::UnknownRoutine { .. })));
    Ok(())
}

#[test]
fn the_task_settings_say_their_state_and_propose_a_change() {
    let off = TaskSettings::default();
    assert!(off.describe().contains(": off."));
    let proposal = off.propose(true);
    assert_eq!(
        proposal,
        ChatSettings {
            background: true,
            before: false
        }
    );
    assert!(TaskSettings::accepted(proposal).background);
    assert!(
        TaskSettings::accepted(proposal)
            .describe()
            .contains(": on.")
    );
}
