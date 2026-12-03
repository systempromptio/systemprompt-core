//! The notices of a lapsed sign-in and of the person's session ending.
//!
//! A lapse says why, what is kept, what is withheld and how signing in again
//! resumes. The person's session ending (`session-ended`) keeps the device
//! credential, so scheduled runs go on; chats and the Drive wait for a new
//! device link, which renews the key and the session together. A refused
//! credential keeps the instance, its place, its name, its project order and
//! the local sessions, and withholds everything that reaches the instance
//! until the same browser sign-in runs again. The expiry notice shows once per
//! session: dismissing it records the end it was shown for.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_device::accounts::AccountsSnapshot;
use systemprompt_device::client::ClientError;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{AccountStatus, SignInOutcome};

use super::ledger::{InstanceLedger, LapseReason};
use super::page::{InstanceName, instance_name};
use super::status::InstanceObservations;

/// What stays while an instance waits for a new sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptWork {
    Instance,
    ProjectOrder,
    LocalSessions,
    DeviceCredential,
    ScheduledRuns,
}

/// What waits until the person signs in again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithheldWork {
    Chats,
    Drive,
    Sync,
    ScheduledRuns,
}

/// How signing in again resumes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeSignIn {
    pub url: String,
    pub renews_key: bool,
    pub keep: bool,
}

/// What a window says of an instance whose sign-in lapsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LapseNotice {
    pub account: AccountId,
    pub name: InstanceName,
    pub reason: LapseReason,
    pub at: DateTime<Utc>,
    pub kept: Vec<KeptWork>,
    pub withheld: Vec<WithheldWork>,
    pub resume: ResumeSignIn,
    pub waiting: bool,
}

/// The notice that the person's session ends within a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpiryNotice {
    pub account: AccountId,
    pub url: String,
    pub until: DateTime<Utc>,
}

/// Why signing in again did not end signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconnectFailure {
    Denied,
    Expired,
    Unreachable,
    Failed,
}

#[must_use]
pub fn lapse_notice(
    accounts: &AccountsSnapshot,
    ledger: &InstanceLedger,
    account: &AccountId,
) -> Option<LapseNotice> {
    let view = accounts.accounts.iter().find(|view| &view.id == account)?;
    let lapse = ledger.entry(account)?.lapse.as_ref()?;
    let ended = lapse.reason == LapseReason::SessionEnded;
    let mut kept = vec![
        KeptWork::Instance,
        KeptWork::ProjectOrder,
        KeptWork::LocalSessions,
    ];
    let withheld = if ended {
        kept.extend([KeptWork::DeviceCredential, KeptWork::ScheduledRuns]);
        vec![WithheldWork::Chats, WithheldWork::Drive]
    } else {
        vec![
            WithheldWork::Chats,
            WithheldWork::Drive,
            WithheldWork::Sync,
            WithheldWork::ScheduledRuns,
        ]
    };
    Some(LapseNotice {
        account: account.clone(),
        name: instance_name(view, ledger, &accounts.accounts),
        reason: lapse.reason,
        at: lapse.at,
        kept,
        withheld,
        resume: ResumeSignIn {
            url: view.url.clone(),
            renews_key: ended,
            keep: lapse.kept,
        },
        waiting: accounts.signing_in.as_deref() == Some(view.url.as_str()),
    })
}

#[must_use]
pub fn expiry_notice(
    accounts: &AccountsSnapshot,
    seen: &InstanceObservations,
    warned: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<ExpiryNotice> {
    let account = accounts
        .accounts
        .iter()
        .find(|account| account.active && account.status == AccountStatus::SignedIn)?;
    let person = seen.person(&account.id);
    let until = person.until().filter(|_| person.ends_soon(now))?;
    (Some(until) != warned).then(|| ExpiryNotice {
        account: account.id.clone(),
        url: account.url.clone(),
        until,
    })
}

#[must_use]
pub const fn reconnect_failure(outcome: SignInOutcome) -> Option<ReconnectFailure> {
    match outcome {
        SignInOutcome::SignedIn | SignInOutcome::Cancelled => None,
        SignInOutcome::Denied => Some(ReconnectFailure::Denied),
        SignInOutcome::Expired => Some(ReconnectFailure::Expired),
        SignInOutcome::Failed(systemprompt_device::view::SignInFailure::Unreachable) => {
            Some(ReconnectFailure::Unreachable)
        },
        SignInOutcome::Failed(_) => Some(ReconnectFailure::Failed),
    }
}

#[must_use]
pub const fn lapse_reason(error: &ClientError, fresh_session: bool) -> Option<LapseReason> {
    match error {
        ClientError::Unauthorized { .. } | ClientError::SessionMismatch { .. } => {
            Some(if fresh_session {
                LapseReason::Refused
            } else {
                LapseReason::Revoked
            })
        },
        _ => None,
    }
}
