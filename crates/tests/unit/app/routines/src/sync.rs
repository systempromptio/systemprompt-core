//! The routines sync between devices through a fake Governance, ported from the
//! desktop app's sync tests.

use std::collections::BTreeMap;

use systemprompt_routines::model::{DeviceId, RoutineDefinition, RoutineId, SyncAccountId};
use systemprompt_routines::store::{
    LocalEdit, RemoteRow, StoredRoutines, SyncDevice, SyncPass, SyncSent, apply_edit,
};

use crate::fake_governance::FakeGovernance;
use crate::fixtures::{TestResult, definition};

/// One device: its store, account and identity.
#[derive(Debug)]
pub(crate) struct Device {
    pub(crate) state: StoredRoutines,
    pub(crate) account: SyncAccountId,
    pub(crate) me: SyncDevice,
}

impl Device {
    pub(crate) fn new(
        digit: char,
        name: &str,
    ) -> Result<Self, systemprompt_routines::RoutinesError> {
        Ok(Self {
            state: StoredRoutines::default(),
            account: SyncAccountId::try_new("account")?,
            me: SyncDevice {
                id: DeviceId::try_new(digit.to_string().repeat(32))?,
                name: name.to_owned(),
            },
        })
    }

    pub(crate) fn edit(
        &mut self,
        edit: LocalEdit,
    ) -> Result<(), systemprompt_routines::RoutinesError> {
        apply_edit(&mut self.state, edit, 1_000, Some(self.account.clone()))
    }

    pub(crate) fn sync(&mut self, gov: &mut FakeGovernance) -> bool {
        let mut pass = SyncPass {
            state: &mut self.state,
            account: self.account.clone(),
            device: self.me.clone(),
            now: 2_000,
        };
        if gov.down {
            return false;
        }
        let page = gov.changes(pass.since());
        pass.apply_page(&page);
        pass.prepare();
        while let Some((op, request)) = pass.next_request() {
            let answer = gov.handle(&request);
            if pass.settle(&op, answer.as_ref()) == SyncSent::Offline {
                return false;
            }
        }
        true
    }

    pub(crate) fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .state
            .routines
            .iter()
            .map(|stored| stored.definition.name.clone())
            .collect();
        names.sort();
        names
    }
}

pub(crate) fn routine(name: &str) -> Result<RoutineDefinition, serde_json::Error> {
    definition(&format!(
        r#"{{"name":"{name}","instructions":{{"kind":"prompt","text":"Summarise."}},"enabled":true,"options":{{"permissions":"ask"}}}}"#
    ))
}

pub(crate) fn id(text: &str) -> Result<RoutineId, systemprompt_routines::RoutinesError> {
    RoutineId::try_new(text)
}

#[test]
fn two_devices_converge_after_edits_on_each() -> TestResult {
    let mut gov = FakeGovernance::default();
    let (mut a, mut b) = (Device::new('a', "Mac A")?, Device::new('b', "Mac B")?);
    a.edit(LocalEdit::Create {
        id: id("first")?,
        definition: routine("Digest")?,
    })?;
    assert!(a.sync(&mut gov) && b.sync(&mut gov));
    assert!(
        !b.state
            .routine(&id("first")?)
            .is_some_and(|stored| stored.runs_on(&b.me.id))
    );
    b.edit(LocalEdit::Update {
        id: id("first")?,
        definition: routine("Digest v2")?,
    })?;
    b.edit(LocalEdit::Create {
        id: id("second")?,
        definition: routine("Inbox")?,
    })?;
    b.sync(&mut gov);
    a.sync(&mut gov);
    a.edit(LocalEdit::Pause { id: id("second")? })?;
    a.sync(&mut gov);
    b.sync(&mut gov);
    assert_eq!(a.names(), ["Digest v2", "Inbox"]);
    assert_eq!(b.names(), a.names());
    assert!(
        !b.state
            .routine(&id("second")?)
            .is_some_and(|stored| stored.definition.enabled)
    );
    let here = |device: &Device, name: &str| {
        device
            .state
            .routine(&RoutineId::try_new(name).ok()?)
            .map(|stored| stored.runs_on(&device.me.id))
    };
    assert_eq!(
        (here(&a, "first"), here(&a, "second")),
        (Some(true), Some(false))
    );
    let revisions = |device: &Device| {
        device
            .state
            .routines
            .iter()
            .map(|stored| (stored.id.clone(), stored.revision))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(revisions(&a), revisions(&b));
    assert!(a.state.outbox().is_empty() && b.state.outbox().is_empty());
    Ok(())
}

#[test]
fn the_outbox_survives_and_flushes_in_order() -> TestResult {
    let mut gov = FakeGovernance::default();
    let mut a = Device::new('a', "Mac A")?;
    a.edit(LocalEdit::Create {
        id: id("first")?,
        definition: routine("Digest")?,
    })?;
    a.sync(&mut gov);
    gov.down = true;
    a.edit(LocalEdit::Update {
        id: id("first")?,
        definition: routine("Digest v2")?,
    })?;
    a.edit(LocalEdit::Create {
        id: id("second")?,
        definition: routine("Inbox")?,
    })?;
    a.edit(LocalEdit::Update {
        id: id("first")?,
        definition: routine("Digest v3")?,
    })?;
    assert!(!a.sync(&mut gov));
    let kinds: Vec<String> = a
        .state
        .outbox()
        .iter()
        .map(|op| op.routine().to_string())
        .collect();
    assert_eq!(kinds, ["first", "second", "first"]);
    let restored: StoredRoutines = serde_json::from_str(&serde_json::to_string(&a.state)?)?;
    a.state = restored;
    gov.down = false;
    gov.requests.clear();
    assert!(a.sync(&mut gov));
    assert_eq!(
        gov.requests,
        ["PUT /routines/second -", "PUT /routines/first 1"]
    );
    let held = gov
        .rows
        .get(&id("first")?)
        .and_then(RemoteRow::decoded)
        .map(|found| found.name);
    assert_eq!(held.as_deref(), Some("Digest v3"));
    assert_eq!(a.state.outbox().len(), 0);
    Ok(())
}
