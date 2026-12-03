use systemprompt_device::view::AccountStatus;
use systemprompt_harness::client::instances::{
    InstanceHealth, InstanceName, InstanceObservations, InstanceRowAction, InstanceStatus,
    LapseReason, ListStep, PageInputs, PersonSession, VersionGap, instance_status, instances_page,
};

use super::support::{account, at, id, lapse, ledger_of, snapshot};

#[test]
fn rows_follow_the_ledger_order_with_their_actions() {
    let accounts = snapshot(vec![
        account("a", "A", true, AccountStatus::SignedIn),
        account("b", "B", false, AccountStatus::SignedIn),
        account("c", "C", false, AccountStatus::SignedOut),
    ]);
    let mut ledger = ledger_of(&accounts);
    assert!(ledger.step(&id("c"), ListStep::Up));
    let seen = InstanceObservations::default();
    let page = instances_page(PageInputs {
        accounts: &accounts,
        ledger: &ledger,
        seen: &seen,
        confirming: None,
    });
    let ids: Vec<&str> = page.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, ["a", "c", "b"]);
    assert_eq!(
        page.rows[0].actions,
        [
            InstanceRowAction::Rename,
            InstanceRowAction::MoveDown,
            InstanceRowAction::SignOut,
            InstanceRowAction::Remove
        ]
    );
    assert_eq!(
        page.rows[1].actions,
        [
            InstanceRowAction::SignIn,
            InstanceRowAction::Rename,
            InstanceRowAction::MoveUp,
            InstanceRowAction::MoveDown,
            InstanceRowAction::Remove
        ]
    );
    assert_eq!(page.rows[2].actions[0], InstanceRowAction::MakeActive);
}

#[test]
fn a_custom_name_wins_and_a_shared_one_gets_its_host() {
    let accounts = snapshot(vec![
        account("a", "Acme", true, AccountStatus::SignedIn),
        account("b", "Other", false, AccountStatus::SignedIn),
    ]);
    let mut ledger = ledger_of(&accounts);
    assert_eq!(ledger.rename(&id("b"), "acme"), Ok(true));
    let seen = InstanceObservations::default();
    let page = instances_page(PageInputs {
        accounts: &accounts,
        ledger: &ledger,
        seen: &seen,
        confirming: Some(&id("a")),
    });
    assert_eq!(
        page.rows[1].name,
        InstanceName::LabelAndHost {
            label: "acme".to_owned(),
            host: "b.example.com".to_owned()
        }
    );
    assert!(page.rows[1].custom_name);
    let confirm = page
        .confirm
        .as_ref()
        .map(|confirm| (confirm.active, confirm.successor.clone()));
    assert_eq!(confirm, Some((true, Some(id("b")))));
}

#[test]
fn the_status_reads_lapse_then_sign_in_then_person_floor_and_reach() {
    let signed_in = account("a", "A", true, AccountStatus::SignedIn);
    let mut ledger = ledger_of(&snapshot(vec![signed_in.clone()]));
    let mut seen = InstanceObservations::default();
    assert_eq!(
        instance_status(&signed_in, ledger.entry(&id("a")), &seen),
        InstanceStatus::SignedIn
    );
    seen.health
        .insert(id("a"), InstanceHealth::Unreachable { since: at(5) });
    assert_eq!(
        instance_status(&signed_in, ledger.entry(&id("a")), &seen),
        InstanceStatus::Unreachable { since: at(5) }
    );
    let (Ok(floor), Ok(running)) = ("2.0.0".parse(), "1.0.0".parse()) else {
        unreachable!("the versions parse");
    };
    let gap = Box::new(VersionGap { floor, running });
    seen.health
        .insert(id("a"), InstanceHealth::BelowFloor(gap.clone()));
    assert_eq!(
        instance_status(&signed_in, ledger.entry(&id("a")), &seen),
        InstanceStatus::VersionTooOld(gap)
    );
    seen.person.insert(id("a"), PersonSession::Ended);
    assert_eq!(
        instance_status(&signed_in, ledger.entry(&id("a")), &seen),
        InstanceStatus::PersonSessionExpired
    );
    ledger.lapse(&id("a"), lapse(LapseReason::Revoked, true));
    let signed_out = account("a", "A", false, AccountStatus::SignedOut);
    let status = instance_status(&signed_out, ledger.entry(&id("a")), &seen);
    assert_eq!(
        status,
        InstanceStatus::SessionLapsed {
            reason: LapseReason::Revoked
        }
    );
    assert!(status.needs_sign_in());
}
