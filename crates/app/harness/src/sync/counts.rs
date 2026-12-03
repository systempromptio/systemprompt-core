//! What each signed-in account last synced.
//!
//! The counts are kept for every account, not only the active one: those a
//! finished sync published, recorded as the status reports them, so a switch
//! of account never forgets the one before. An instance never synced in this
//! run is counted from its first manifest summary instead
//! ([`with_summaries`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::Arc;

use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{InstanceSummary, SyncCounts, SyncStatus};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// Every account's last synced counts, by account.
pub type AccountCounts = HashMap<AccountId, SyncCounts>;

pub(crate) async fn follow(
    mut status: watch::Receiver<SyncStatus>,
    counts: Arc<watch::Sender<AccountCounts>>,
    cancel: CancellationToken,
) {
    loop {
        record(&status.borrow_and_update(), &counts);
        tokio::select! {
            () = cancel.cancelled() => break,
            changed = status.changed() => {
                if changed.is_err() {
                    break;
                }
            },
        }
    }
}

fn record(status: &SyncStatus, counts: &watch::Sender<AccountCounts>) {
    let SyncStatus::Synced {
        account,
        counts: synced,
        ..
    } = status
    else {
        return;
    };
    counts.send_if_modified(|held| {
        if held.get(account) == Some(synced) {
            return false;
        }
        held.insert(account.clone(), synced.clone());
        true
    });
}

#[must_use]
pub fn with_summaries<A: BuildHasher, B: BuildHasher>(
    synced: &HashMap<AccountId, SyncCounts, A>,
    summaries: &HashMap<AccountId, InstanceSummary, B>,
) -> HashMap<AccountId, InstanceSummary> {
    let mut merged: HashMap<AccountId, InstanceSummary> = summaries
        .iter()
        .map(|(account, summary)| (account.clone(), summary.clone()))
        .collect();
    for (account, counts) in synced {
        let role = summaries
            .get(account)
            .and_then(|summary| summary.role.clone());
        merged.insert(
            account.clone(),
            InstanceSummary {
                skills: counts.skills,
                agents: counts.agents,
                mcp: counts.mcp,
                role,
            },
        );
    }
    merged
}
