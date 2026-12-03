use chrono::TimeDelta;
use systemprompt_device::view::{AccountStatus, SyncCounts, SyncErrorKind, SyncStatus};
use systemprompt_harness::client::instances::{
    InstanceObservations, LapseReason, PersonSession, PillIcon, PillInputs, PillTone, PillWord,
    instance_pill, pill_switches,
};

use super::support::{account, at, id, lapse, ledger_of, snapshot};

fn look(
    sync: Option<&SyncStatus>,
    seen: &InstanceObservations,
) -> Option<(PillIcon, PillTone, PillWord)> {
    let accounts = snapshot(vec![
        account("a", "A", true, AccountStatus::SignedIn),
        account("b", "B", false, AccountStatus::SignedIn),
    ]);
    let ledger = ledger_of(&accounts);
    instance_pill(PillInputs {
        accounts: &accounts,
        ledger: &ledger,
        seen,
        sync,
        now: at(0),
    })
    .map(|pill| (pill.icon, pill.tone, pill.word))
}

#[test]
fn the_pill_follows_the_sync_of_the_active_instance() {
    let seen = InstanceObservations::default();
    assert_eq!(
        look(None, &seen),
        Some((PillIcon::Server, PillTone::Neutral, PillWord::Waiting))
    );
    let synced = SyncStatus::Synced {
        account: id("a"),
        at: at(0),
        counts: SyncCounts::default(),
    };
    assert_eq!(
        look(Some(&synced), &seen),
        Some((PillIcon::Check, PillTone::Success, PillWord::Connected))
    );
    let failed = SyncStatus::Error {
        account: id("a"),
        kind: SyncErrorKind::Unreachable,
        at: at(0),
    };
    assert_eq!(
        look(Some(&failed), &seen),
        Some((PillIcon::Alert, PillTone::Danger, PillWord::Error))
    );
    let other = SyncStatus::Syncing { account: id("b") };
    assert_eq!(
        look(Some(&other), &seen).map(|look| look.2),
        Some(PillWord::Waiting)
    );
}

#[test]
fn the_person_session_ending_within_a_day_warns() {
    let mut seen = InstanceObservations::default();
    seen.person.insert(
        id("a"),
        PersonSession::On {
            until: at(0) + TimeDelta::hours(3),
        },
    );
    assert_eq!(
        look(None, &seen),
        Some((PillIcon::Alert, PillTone::Warning, PillWord::Expiring))
    );
    seen.person.insert(
        id("a"),
        PersonSession::On {
            until: at(0) + TimeDelta::hours(30),
        },
    );
    assert_eq!(
        look(None, &seen).map(|look| look.2),
        Some(PillWord::Waiting)
    );
}

#[test]
fn a_lapsed_active_instance_keeps_the_pill_and_leaves_the_switches() {
    let accounts = snapshot(vec![
        account("a", "A", false, AccountStatus::SignedOut),
        account("b", "B", false, AccountStatus::SignedIn),
    ]);
    let mut ledger = ledger_of(&accounts);
    ledger.lapse(&id("a"), lapse(LapseReason::Refused, true));
    let seen = InstanceObservations::default();
    let pill = instance_pill(PillInputs {
        accounts: &accounts,
        ledger: &ledger,
        seen: &seen,
        sync: None,
        now: at(0),
    });
    assert_eq!(
        pill.map(|pill| (pill.account, pill.word)),
        Some((id("a"), PillWord::SignIn))
    );
    let switches: Vec<_> = pill_switches(&accounts, &ledger)
        .into_iter()
        .map(|switch| switch.account)
        .collect();
    assert_eq!(switches, [id("b")]);
}
