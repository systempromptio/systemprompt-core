//! Conflicts, tombstones, moves, claims and accounts in the routines sync.

use systemprompt_routines::clock::{ClockPlan, MissReason, PlanRecord, RecordState};
use systemprompt_routines::model::SyncAccountId;
use systemprompt_routines::store::{DeviceOwner, LocalEdit, RemoteRow, take_plan};

use crate::fake_governance::FakeGovernance;
use crate::fixtures::TestResult;
use crate::sync::{Device, id, routine};

fn missed(due: i64) -> ClockPlan {
    let record = PlanRecord {
        due,
        state: RecordState::Missed,
        reason: MissReason::Closed,
        attempt: None,
    };
    ClockPlan {
        due: Some(due),
        run: None,
        records: vec![record],
    }
}

#[test]
fn a_conflict_keeps_the_server_row_and_flags_it() -> TestResult {
    let mut gov = FakeGovernance::default();
    let (mut a, mut b) = (Device::new('a', "Mac A")?, Device::new('b', "Mac B")?);
    a.edit(LocalEdit::Create {
        id: id("r")?,
        definition: routine("Digest")?,
    })?;
    a.sync(&mut gov);
    b.sync(&mut gov);
    b.edit(LocalEdit::Update {
        id: id("r")?,
        definition: routine("Edited on B")?,
    })?;
    b.sync(&mut gov);
    a.edit(LocalEdit::Update {
        id: id("r")?,
        definition: routine("Edited on A")?,
    })?;
    a.sync(&mut gov);
    let kept = a.state.routine(&id("r")?).cloned();
    assert_eq!(
        kept.as_ref().map(|stored| stored.definition.name.as_str()),
        Some("Edited on B")
    );
    assert!(kept.is_some_and(|stored| stored.conflict.is_some()));
    assert_eq!(a.state.outbox().len(), 0);
    a.edit(LocalEdit::Update {
        id: id("r")?,
        definition: routine("Edited on A again")?,
    })?;
    a.sync(&mut gov);
    assert!(
        a.state
            .routine(&id("r")?)
            .is_some_and(|stored| stored.conflict.is_none())
    );
    let held = gov
        .rows
        .get(&id("r")?)
        .and_then(RemoteRow::decoded)
        .map(|found| found.name);
    assert_eq!(held.as_deref(), Some("Edited on A again"));
    Ok(())
}

#[test]
fn a_lost_answer_is_taken_quietly() -> TestResult {
    let mut gov = FakeGovernance::default();
    let mut a = Device::new('a', "Mac A")?;
    gov.lose = true;
    a.edit(LocalEdit::Create {
        id: id("lost")?,
        definition: routine("Lost answer")?,
    })?;
    assert!(!a.sync(&mut gov));
    assert!(a.sync(&mut gov));
    assert_eq!(
        gov.requests
            .iter()
            .filter(|line| *line == "PUT /routines/lost -")
            .count(),
        2
    );
    let stored = a.state.routine(&id("lost")?);
    assert!(stored.is_some_and(|stored| stored.conflict.is_none() && stored.revision == Some(1)));
    Ok(())
}

#[test]
fn a_tombstone_removes_the_routine_and_its_runs() -> TestResult {
    let mut gov = FakeGovernance::default();
    let (mut a, mut b) = (Device::new('a', "Mac A")?, Device::new('b', "Mac B")?);
    a.edit(LocalEdit::Create {
        id: id("first")?,
        definition: routine("Digest")?,
    })?;
    a.edit(LocalEdit::Create {
        id: id("second")?,
        definition: routine("Inbox")?,
    })?;
    a.sync(&mut gov);
    take_plan(&mut a.state, &id("first")?, &missed(5))?;
    b.sync(&mut gov);
    assert_eq!(b.names(), ["Digest", "Inbox"]);
    a.edit(LocalEdit::Remove { id: id("first")? })?;
    a.sync(&mut gov);
    assert!(gov.rows.get(&id("first")?).is_some_and(|row| row.deleted));
    gov.delete(&id("second")?, None);
    b.sync(&mut gov);
    a.sync(&mut gov);
    assert!(a.names().is_empty() && b.names().is_empty());
    assert_eq!(a.state.runs.len(), 0);
    Ok(())
}

#[test]
fn a_move_changes_the_owner_and_only_the_owner_reports_runs() -> TestResult {
    let mut gov = FakeGovernance::default();
    let (mut a, mut b) = (Device::new('a', "Mac A")?, Device::new('b', "Mac B")?);
    a.edit(LocalEdit::Create {
        id: id("r")?,
        definition: routine("Digest")?,
    })?;
    a.sync(&mut gov);
    b.sync(&mut gov);
    let owner = DeviceOwner {
        device: b.me.id.clone(),
        name: b.me.name.clone(),
    };
    b.edit(LocalEdit::MoveHere {
        id: id("r")?,
        owner,
    })?;
    b.sync(&mut gov);
    a.sync(&mut gov);
    assert!(gov.requests.contains(&"PUT /routines/r 1".to_owned()));
    let row = gov.rows.get(&id("r")?).cloned();
    assert_eq!(
        row.map(|row| (row.owner_name, row.revision)),
        Some((Some("Mac B".to_owned()), 2))
    );
    take_plan(&mut a.state, &id("r")?, &missed(5))?;
    take_plan(&mut b.state, &id("r")?, &missed(6))?;
    a.sync(&mut gov);
    b.sync(&mut gov);
    let reported: Vec<_> = gov.runs.iter().map(|run| run.device.clone()).collect();
    assert_eq!(reported, [b.me.id.clone()]);
    Ok(())
}

#[test]
fn first_sync_uploads_and_an_unclaimed_routine_is_claimed() -> TestResult {
    let mut gov = FakeGovernance::default();
    let mut a = Device::new('a', "Mac A")?;
    a.edit(LocalEdit::Create {
        id: id("legacy")?,
        definition: routine("Legacy")?,
    })?;
    a.state.outbox = None;
    a.sync(&mut gov);
    let row = gov.rows.get(&id("legacy")?).cloned();
    assert_eq!(
        row.and_then(|row| row.owner_device),
        Some(a.me.id.to_string())
    );
    gov.add_unclaimed(&id("made")?, &routine("Made in Governance")?);
    a.sync(&mut gov);
    let stored = a.state.routine(&id("made")?);
    assert!(stored.is_some_and(|stored| stored.runs_on(&a.me.id) && stored.conflict.is_none()));
    Ok(())
}

#[test]
fn accounts_are_kept_apart() -> TestResult {
    let mut gov_a = FakeGovernance::default();
    let mut gov_b = FakeGovernance::default();
    let mut device = Device::new('a', "Mac A")?;
    device.edit(LocalEdit::Create {
        id: id("a-daily")?,
        definition: routine("A daily")?,
    })?;
    device.sync(&mut gov_a);
    gov_a.down = true;
    device.edit(LocalEdit::Create {
        id: id("a-offline")?,
        definition: routine("A offline")?,
    })?;
    device.account = SyncAccountId::try_new("other")?;
    device.edit(LocalEdit::Create {
        id: id("b-own")?,
        definition: routine("B routine")?,
    })?;
    device.sync(&mut gov_b);
    assert_eq!(
        gov_b
            .rows
            .keys()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["b-own"]
    );
    device.account = SyncAccountId::try_new("account")?;
    gov_a.down = false;
    device.sync(&mut gov_a);
    let mut held: Vec<String> = gov_a.rows.keys().map(ToString::to_string).collect();
    held.sort();
    assert_eq!(held, ["a-daily", "a-offline"]);
    Ok(())
}
