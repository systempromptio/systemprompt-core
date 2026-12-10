//! Rows-only marks: a root marked stays marked until a baseline of it is
//! restored or it is removed; the root of a sub-task's session is found
//! through its parents.

use systemprompt_engine::store::{Change, Recorded, Store};
use systemprompt_models::session::NewSession;

use crate::store::support::{TestResult, session};

#[test]
fn a_mark_is_cleared_by_a_baseline_of_its_root() -> TestResult {
    let store = Store::new();
    let root = session(&store)?;
    store.mark_index_only(&root.id);
    assert!(store.is_index_only(&root.id));
    store.restore(vec![Change::SessionUpdated(Box::new(root.clone()))]);
    assert!(
        store.is_index_only(&root.id),
        "a row restated alone keeps it"
    );
    store.restore_recorded(vec![Recorded {
        change: Change::SessionUpdated(Box::new(root.clone())),
        baseline: true,
    }]);
    assert!(!store.is_index_only(&root.id));
    Ok(())
}

#[test]
fn a_mark_is_cleared_explicitly_and_with_its_session() -> TestResult {
    let store = Store::new();
    let root = session(&store)?;
    store.mark_index_only(&root.id);
    store.clear_index_only(&root.id);
    assert!(!store.is_index_only(&root.id));
    store.mark_index_only(&root.id);
    store.delete_session(&root.id)?;
    assert!(!store.is_index_only(&root.id));
    Ok(())
}

#[test]
fn the_root_of_a_sub_task_is_found_through_its_parents() -> TestResult {
    let store = Store::new();
    let root = session(&store)?;
    let mut sub = NewSession::new(root.project_id.clone(), "/work/demo");
    sub.parent_id = Some(root.id.clone());
    let child = store.create_session(sub)?;
    let mut deeper = NewSession::new(root.project_id.clone(), "/work/demo");
    deeper.parent_id = Some(child.id.clone());
    let grandchild = store.create_session(deeper)?;
    assert_eq!(store.root_of(&grandchild.id), Some(root.id.clone()));
    assert_eq!(store.root_of(&root.id), Some(root.id));
    Ok(())
}
