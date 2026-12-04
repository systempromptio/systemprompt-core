//! The instances of one install: several known, one active.
//!
//! The account store (`systemprompt_device::accounts::Accounts`) holds the
//! instances, their credentials, sign-in, trust and the active one; this
//! module arranges what a desktop host keeps around it: the person's order and
//! names, the lapse that waits for a new sign-in, the per-instance status,
//! the Instances page and its add-by-address field, the instance pill, the
//! lapse and expiry notices, the device's name and each instance's project
//! order. Every model here is pure; [`InstanceBook`] saves the ledger.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod add;
mod address;
mod ledger;
mod naming;
mod notice;
mod page;
mod pill;
mod probe;
mod projects;
mod status;
mod store;

pub use add::{
    AddInstance, AddInstanceState, AddProblem, AddStatus, AddressProbe, AddressProber, ProbedFacts,
};
pub use address::{AddressProblem, InstanceUrl};
pub use ledger::{
    InstanceEntry, InstanceLedger, LEDGER_VERSION, LapseReason, LapseRecord, ListStep, NAME_LIMIT,
    RenameError,
};
pub use naming::{ThisDevice, computer_label, device_name};
pub use notice::{
    ExpiryNotice, KeptWork, LapseNotice, ReconnectFailure, ResumeSignIn, WithheldWork,
    expiry_notice, lapse_notice, lapse_reason, reconnect_failure,
};
pub use page::{
    InstanceName, InstanceRow, InstanceRowAction, InstancesPage, PageInputs, RemoveConfirm,
    instance_name, instances_page,
};
pub use pill::{
    InstancePill, PillIcon, PillInputs, PillSwitch, PillTone, PillWord, instance_pill,
    pill_account, pill_switches,
};
pub use probe::DiscoveryProber;
pub use projects::{ProjectPlace, arrange, moved, stepped, with_shown};
pub use status::{
    InstanceHealth, InstanceObservations, InstanceStatus, PERSON_WARNING_HOURS, PersonSession,
    VersionGap, instance_status,
};
pub use store::{FileLedgerStore, InstanceBook, LedgerStore, LedgerStoreError, MemoryLedgerStore};
