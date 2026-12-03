use systemprompt_device::view::AccountStatus;
use systemprompt_harness::client::instances::{
    ListStep, ProjectPlace, arrange, moved, stepped, with_shown,
};
use systemprompt_identifiers::engine::{IdClock, ProjectId};

use super::support::{account, id, ledger_of, snapshot};

fn projects(count: usize) -> Vec<ProjectId> {
    let clock = IdClock::new();
    (0..count).map(|_| ProjectId::mint(&clock)).collect()
}

#[test]
fn shown_projects_are_appended_and_arranged_by_the_saved_order() {
    let p = projects(4);
    let saved = vec![p[2].clone(), p[0].clone()];
    let order = with_shown(&saved, &[p[0].clone(), p[1].clone(), p[2].clone()]);
    assert_eq!(order, [p[2].clone(), p[0].clone(), p[1].clone()]);
    assert_eq!(
        arrange(&saved, &[p[3].clone(), p[0].clone(), p[2].clone()]),
        [p[2].clone(), p[0].clone(), p[3].clone()]
    );
}

#[test]
fn a_drop_moves_before_or_after_and_a_no_op_reports_nothing() {
    let p = projects(3);
    assert_eq!(
        moved(&p, &p[0], &p[2], ProjectPlace::After),
        Some(vec![p[1].clone(), p[2].clone(), p[0].clone()])
    );
    assert_eq!(moved(&p, &p[0], &p[1], ProjectPlace::Before), None);
    assert_eq!(moved(&p, &p[0], &p[0], ProjectPlace::After), None);
    assert_eq!(stepped(&p, &p, &p[0], ListStep::Up), None);
    assert_eq!(
        stepped(&p, &[p[0].clone(), p[2].clone()], &p[0], ListStep::Down),
        Some(vec![p[1].clone(), p[2].clone(), p[0].clone()])
    );
}

#[test]
fn the_order_is_kept_per_instance() {
    let p = projects(2);
    let accounts = snapshot(vec![
        account("a", "A", true, AccountStatus::SignedIn),
        account("b", "B", false, AccountStatus::SignedIn),
    ]);
    let mut ledger = ledger_of(&accounts);
    assert!(ledger.note_projects(&id("a"), &p));
    assert!(!ledger.note_projects(&id("a"), &p));
    assert!(ledger.move_project(&id("a"), &p[1], &p[0], ProjectPlace::Before));
    assert_eq!(ledger.project_order(&id("a")), [p[1].clone(), p[0].clone()]);
    assert_eq!(ledger.project_order(&id("b")), []);
    assert!(ledger.step_project(&id("b"), &p, &p[0], ListStep::Down));
    assert_eq!(ledger.project_order(&id("b")), [p[1].clone(), p[0].clone()]);
}
