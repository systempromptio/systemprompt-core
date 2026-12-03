//! The running sync's progress: items applied out of the total, published on
//! the status only while it says this account is syncing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::SyncStatus;
use tokio::sync::watch;

pub(super) fn progress(
    status: &watch::Sender<SyncStatus>,
    account: &AccountId,
    applied: u32,
    total: u32,
) {
    status.send_if_modified(|current| match current {
        SyncStatus::Syncing {
            account: syncing,
            applied: was,
            total: of,
        } if syncing == account && (*was != applied || *of != total) => {
            *was = applied;
            *of = total;
            true
        },
        _ => false,
    });
}
