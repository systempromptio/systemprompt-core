//! Adding an instance by its address: the field checks what was typed,
//! probes it and says whether it can be added.
//!
//! `input` takes what was typed and starts a new attempt; the host calls
//! `settle` once typing pauses (`DynWork` waits 500 ms, or the field's blur).
//! An answer for an attempt a later edit replaced is dropped. An address the
//! install already knows reads as `Known`, so adding it again opens the
//! existing instance; a build below the instance's floor, an address that does
//! not answer or does not serve this app reads as `Invalid`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::AccountView;

use super::address::{AddressProblem, InstanceUrl};
use super::status::VersionGap;
use crate::client::core::StateCell;

/// What an instance said of itself before anyone signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedFacts {
    pub url: InstanceUrl,
    pub host: String,
    pub label: String,
    pub sign_in_hint: Option<String>,
}

/// What a probe found at an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddressProbe {
    Instance(ProbedFacts),
    Unreachable,
    Incompatible,
    HarnessHostWithheld,
    BelowFloor(Box<VersionGap>),
}

/// Probes an address for the Instances page.
///
/// Held as `Arc<dyn AddressProber>` by [`AddInstance`], hence `async_trait`.
#[async_trait]
pub trait AddressProber: Send + Sync + fmt::Debug {
    async fn probe(&self, url: &InstanceUrl) -> AddressProbe;
}

/// Why an address cannot be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddProblem {
    Format,
    Unreachable,
    Incompatible,
    HarnessHostWithheld,
    VersionTooOld(Box<VersionGap>),
}

/// How the address field stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddStatus {
    Empty,
    Typing,
    Checking,
    Known { account: AccountId },
    Valid(ProbedFacts),
    Invalid(AddProblem),
}

/// The address field: what was typed and how it checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddInstanceState {
    pub typed: String,
    pub status: AddStatus,
}

/// The add-an-instance machine.
#[derive(Clone)]
pub struct AddInstance {
    cell: StateCell<AddInstanceState>,
    prober: Arc<dyn AddressProber>,
    attempt: Arc<AtomicU64>,
}

impl fmt::Debug for AddInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AddInstance")
            .field("state", &self.cell.get())
            .finish_non_exhaustive()
    }
}

impl AddInstance {
    #[must_use]
    pub fn new(prober: Arc<dyn AddressProber>) -> Self {
        Self {
            cell: StateCell::new(AddInstanceState {
                typed: String::new(),
                status: AddStatus::Empty,
            }),
            prober,
            attempt: Arc::new(AtomicU64::new(0)),
        }
    }

    #[must_use]
    pub fn state(&self) -> AddInstanceState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<AddInstanceState> {
        &self.cell
    }

    pub fn input(&self, typed: &str) {
        self.attempt.fetch_add(1, Ordering::SeqCst);
        let status = if typed.trim().is_empty() {
            AddStatus::Empty
        } else {
            AddStatus::Typing
        };
        self.cell.set(AddInstanceState {
            typed: typed.to_owned(),
            status,
        });
    }

    pub fn reset(&self) {
        self.input("");
    }

    pub async fn settle(&self, known: &[AccountView]) {
        let state = self.cell.get();
        if state.status != AddStatus::Typing {
            return;
        }
        let url = match InstanceUrl::parse(&state.typed) {
            Ok(url) => url,
            Err(AddressProblem::Empty) => return self.finish(AddStatus::Empty),
            Err(AddressProblem::Format) => {
                return self.finish(AddStatus::Invalid(AddProblem::Format));
            },
        };
        if let Some(account) = known.iter().find(|account| url.names(&account.url)) {
            return self.finish(AddStatus::Known {
                account: account.id.clone(),
            });
        }
        let attempt = self.attempt.load(Ordering::SeqCst);
        self.cell.update(|state| state.status = AddStatus::Checking);
        let probe = self.prober.probe(&url).await;
        if self.attempt.load(Ordering::SeqCst) != attempt {
            return;
        }
        self.finish(status_of(probe));
    }

    fn finish(&self, status: AddStatus) {
        self.cell.update(|state| state.status = status);
    }
}

fn status_of(probe: AddressProbe) -> AddStatus {
    match probe {
        AddressProbe::Instance(facts) => AddStatus::Valid(facts),
        AddressProbe::Unreachable => AddStatus::Invalid(AddProblem::Unreachable),
        AddressProbe::Incompatible => AddStatus::Invalid(AddProblem::Incompatible),
        AddressProbe::HarnessHostWithheld => AddStatus::Invalid(AddProblem::HarnessHostWithheld),
        AddressProbe::BelowFloor(gap) => AddStatus::Invalid(AddProblem::VersionTooOld(gap)),
    }
}
