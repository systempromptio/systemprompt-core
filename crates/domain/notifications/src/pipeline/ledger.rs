//! [`Ledger`]: what one delivery pass writes back, accumulated per row.
//!
//! A channel success is a `delivered` receipt for its surface. A permanent
//! channel failure is a `deliver:<surface>` row and that surface is never
//! asked again for the notification; a timeout, a retryable channel error or
//! a failed delivery task is a `deliver_retry:<surface>` row and leaves the
//! notification `pending` for the sweep. A row closes as `delivered` once no
//! eligible channel is left to retry, or when this pass is its
//! [`MAX_DELIVERY_ATTEMPTS`]th with a transient failure, which also records
//! a final `delivery_abandoned` row. A row its reader can no longer see is
//! closed with no channel asked; a row whose visibility check failed or
//! timed out is a `deliver_retry:visibility` row, unsent, left for the sweep.
//! Such a pass is not a delivery attempt: the row waits for the provider up
//! to [`MAX_VISIBILITY_WAITS`] passes, and the last closes it unsent with a
//! `visibility_unresolved` row and a warning naming the row and its reader.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_extension::notifications::ChannelError;
use systemprompt_identifiers::{NotificationId, UserId};

use super::{DeliverOutcome, metrics};
use crate::repository::{DeliveryFailure, FailureStage, VISIBILITY_SURFACE};

pub const MAX_DELIVERY_ATTEMPTS: i64 = 5;
pub const DELIVERY_ABANDONED: &str = "delivery_abandoned";
pub const MAX_VISIBILITY_WAITS: i64 = 60;
pub const VISIBILITY_UNRESOLVED: &str = "visibility_unresolved";
const TASK_SURFACE: &str = "task";

pub(super) enum Attempt {
    Delivered,
    Failed(ChannelError),
    TimedOut,
}

pub(super) struct LockedRow {
    pub(super) recipient: UserId,
    pub(super) attempts: i64,
    pub(super) visibility_waits: i64,
}

#[derive(Default)]
pub(super) struct Ledger {
    pub(super) outcome: DeliverOutcome,
    pub(super) receipts: BTreeMap<&'static str, Vec<NotificationId>>,
    pub(super) failures: Vec<DeliveryFailure>,
    pub(super) close: bool,
}

impl Ledger {
    pub(super) fn row(
        &mut self,
        id: &NotificationId,
        row: &LockedRow,
        attempts: Vec<(&'static str, Attempt)>,
    ) {
        let mut retry = false;
        for (surface, attempt) in attempts {
            let (stage, reason) = match attempt {
                Attempt::Delivered => {
                    metrics::delivery(surface, "delivered");
                    self.outcome.delivered += 1;
                    self.receipts.entry(surface).or_default().push(id.clone());
                    continue;
                },
                Attempt::Failed(error) if !error.is_retryable() => {
                    tracing::warn!(notification_id = %id, surface, error = %error, "Notification channel delivery failed permanently");
                    metrics::delivery(surface, "failed");
                    (
                        FailureStage::Deliver {
                            surface: surface.to_owned(),
                        },
                        error.to_string(),
                    )
                },
                Attempt::Failed(error) => {
                    tracing::warn!(notification_id = %id, surface, error = %error, "Notification channel delivery failed");
                    metrics::delivery(surface, "failed");
                    retry = true;
                    (
                        FailureStage::DeliverRetry {
                            surface: surface.to_owned(),
                        },
                        error.to_string(),
                    )
                },
                Attempt::TimedOut => {
                    tracing::warn!(notification_id = %id, surface, "Notification channel delivery timed out");
                    metrics::delivery(surface, "timeout");
                    retry = true;
                    (
                        FailureStage::DeliverRetry {
                            surface: surface.to_owned(),
                        },
                        "channel_timeout".to_owned(),
                    )
                },
            };
            self.fail(id, row, stage, reason);
        }
        self.close(id, row, retry);
    }

    pub(super) fn task_failed(&mut self, id: &NotificationId, row: &LockedRow, reason: String) {
        metrics::delivery(TASK_SURFACE, "failed");
        self.fail(
            id,
            row,
            FailureStage::DeliverRetry {
                surface: TASK_SURFACE.to_owned(),
            },
            reason,
        );
        self.close(id, row, true);
    }

    pub(super) fn withheld(&mut self, id: &NotificationId, row: &LockedRow, hidden: bool) {
        if hidden {
            metrics::delivery(VISIBILITY_SURFACE, "hidden");
            self.close = true;
            return;
        }
        metrics::delivery(VISIBILITY_SURFACE, "unknown");
        self.fail(
            id,
            row,
            FailureStage::DeliverRetry {
                surface: VISIBILITY_SURFACE.to_owned(),
            },
            "visibility_unknown".to_owned(),
        );
        let waits = row.visibility_waits + 1;
        if waits >= MAX_VISIBILITY_WAITS {
            tracing::warn!(notification_id = %id, recipient = %row.recipient, waits, "Notification closed unsent: its visibility was never resolved");
            self.failures.push(DeliveryFailure {
                notification: id.clone(),
                recipient: row.recipient.clone(),
                stage: FailureStage::DeliverAbandoned,
                reason: VISIBILITY_UNRESOLVED.to_owned(),
            });
            self.close = true;
        }
    }

    fn fail(&mut self, id: &NotificationId, row: &LockedRow, stage: FailureStage, reason: String) {
        self.outcome.failed += 1;
        self.failures.push(DeliveryFailure {
            notification: id.clone(),
            recipient: row.recipient.clone(),
            stage,
            reason,
        });
    }

    fn close(&mut self, id: &NotificationId, row: &LockedRow, retry: bool) {
        if !retry {
            self.close = true;
            return;
        }
        if row.attempts + 1 >= MAX_DELIVERY_ATTEMPTS {
            tracing::warn!(notification_id = %id, attempts = row.attempts + 1, "Notification delivery abandoned");
            self.failures.push(DeliveryFailure {
                notification: id.clone(),
                recipient: row.recipient.clone(),
                stage: FailureStage::DeliverAbandoned,
                reason: DELIVERY_ABANDONED.to_owned(),
            });
            self.close = true;
        }
    }
}
