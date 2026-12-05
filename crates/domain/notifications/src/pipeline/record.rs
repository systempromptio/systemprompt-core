//! Writing one delivery pass back: each claimed row's [`Ledger`] is applied
//! in its own short transaction that first finishes the claim, so a pass
//! whose lease was lost writes nothing for that row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::NotificationId;
use systemprompt_models::notifications::ReceiptState;
use tokio::task::JoinError;

use super::deliver::{Claimed, RowResult};
use super::ledger::Ledger;
use super::{DeliverOutcome, NotificationPipeline};
use crate::error::NotificationsResult;
use crate::repository::{
    DeliveryLease, Fenced, NotificationFailureRepository, NotificationReceiptRepository,
    NotificationRepository,
};

impl NotificationPipeline {
    pub(super) async fn record_withheld(&self, withheld: Vec<(Claimed, bool)>) -> DeliverOutcome {
        let mut outcome = DeliverOutcome::default();
        for (entry, hidden) in withheld {
            let mut ledger = Ledger::default();
            ledger.withheld(entry.lease.id(), &entry.row, hidden);
            match self.write_row(&entry.lease, &ledger).await {
                Ok(Fenced::Applied) => outcome.failed += ledger.outcome.failed,
                Ok(Fenced::LeaseLost) => {
                    tracing::warn!(notification_id = %entry.lease.id(), "Notification delivery lease lost; withheld row not recorded");
                },
                Err(error) => {
                    tracing::error!(notification_id = %entry.lease.id(), error = %error, "Withheld notification could not be recorded; the claim expires for the sweep");
                    outcome.failed += 1;
                },
            }
        }
        outcome
    }

    pub(super) async fn record(
        &self,
        results: Vec<Result<RowResult, JoinError>>,
        owners: &HashMap<tokio::task::Id, NotificationId>,
        claimed: &HashMap<NotificationId, Claimed>,
    ) -> DeliverOutcome {
        let mut outcome = DeliverOutcome::default();
        for joined in results {
            let mut ledger = Ledger::default();
            let entry = match joined {
                Ok(result) => {
                    let Some(entry) = claimed.get(&result.id) else {
                        continue;
                    };
                    ledger.row(&result.id, &entry.row, result.attempts);
                    entry
                },
                Err(error) => {
                    let owned = owners.get(&error.id()).and_then(|id| claimed.get(id));
                    let Some(entry) = owned else {
                        tracing::error!(error = %error, "Notification delivery task failed");
                        continue;
                    };
                    let id = entry.lease.id();
                    tracing::error!(notification_id = %id, error = %error, "Notification delivery task failed");
                    ledger.task_failed(id, &entry.row, error.to_string());
                    entry
                },
            };
            match self.write_row(&entry.lease, &ledger).await {
                Ok(Fenced::Applied) => {
                    outcome.delivered += ledger.outcome.delivered;
                    outcome.failed += ledger.outcome.failed;
                },
                Ok(Fenced::LeaseLost) => {
                    tracing::warn!(notification_id = %entry.lease.id(), "Notification delivery lease lost; outcome not recorded");
                },
                Err(error) => {
                    tracing::error!(notification_id = %entry.lease.id(), error = %error, "Notification delivery outcome could not be recorded; the claim expires for the sweep");
                    outcome.failed += ledger.outcome.delivered + ledger.outcome.failed;
                },
            }
        }
        outcome
    }

    async fn write_row(
        &self,
        lease: &DeliveryLease,
        ledger: &Ledger,
    ) -> NotificationsResult<Fenced> {
        let mut tx = self.parts.repos.write_pool().begin().await?;
        if NotificationRepository::finish_claim(&mut tx, lease, ledger.close).await?
            == Fenced::LeaseLost
        {
            tx.rollback().await?;
            return Ok(Fenced::LeaseLost);
        }
        for (surface, ids) in &ledger.receipts {
            NotificationReceiptRepository::record(&mut *tx, ids, surface, ReceiptState::Delivered)
                .await?;
        }
        NotificationFailureRepository::record_deliveries(&mut *tx, &ledger.failures).await?;
        tx.commit().await?;
        Ok(Fenced::Applied)
    }
}
