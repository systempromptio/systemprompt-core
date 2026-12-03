//! The revocation watch, which cuts revoked devices within seconds.
//!
//! Every `revocation_poll` it reads the devices revoked since the last look
//! and cuts their tunnels, so a revocation made by any path (a route, an
//! operator, a sign-out) lands within seconds. It also deletes pairings and
//! mobile sign-in grants that expired a day ago, and drops rings whose
//! envelopes have all aged out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio_util::sync::CancellationToken;

use crate::audit::{RelayAuditEvent, RelayAuditSink};
use crate::clock::RelayClock;
use crate::hub::RelayHub;
use crate::store::RelayStore;

const OVERLAP: chrono::Duration = chrono::Duration::seconds(10);
const RETENTION: chrono::Duration = chrono::Duration::days(1);
const PURGE_EVERY: Duration = Duration::from_mins(10);

/// What the sweeper reads and acts on.
#[derive(Debug, Clone)]
pub struct RelaySweeper {
    pub store: Arc<dyn RelayStore>,
    pub hub: Arc<RelayHub>,
    pub audit: Arc<dyn RelayAuditSink>,
    pub clock: Arc<dyn RelayClock>,
    pub poll: Duration,
}

impl RelaySweeper {
    pub async fn watch(self, token: CancellationToken) {
        let mut cursor = self.clock.now();
        let mut last_purge = tokio::time::Instant::now();
        loop {
            tokio::select! {
                () = token.cancelled() => return,
                () = tokio::time::sleep(self.poll) => {},
            }
            self.sweep(&mut cursor).await;
            self.hub.sweep_rings(std::time::Instant::now());
            if last_purge.elapsed() >= PURGE_EVERY {
                last_purge = tokio::time::Instant::now();
                self.purge().await;
            }
        }
    }

    pub async fn sweep(&self, cursor: &mut DateTime<Utc>) -> usize {
        let revoked = match self.store.list_revoked_since(*cursor - OVERLAP).await {
            Ok(revoked) => revoked,
            Err(error) => {
                tracing::warn!(error = %error, "relay revocation sweep failed");
                return 0;
            },
        };
        let mut cut = 0;
        for device in revoked {
            let closed = self.hub.revoke(device.device);
            if closed > 0 {
                self.audit.record(&RelayAuditEvent::Revoke {
                    user: device.user,
                    device: device.device,
                });
            }
            cut += closed;
            if device.revoked_at > *cursor {
                *cursor = device.revoked_at;
            }
        }
        cut
    }

    pub async fn purge(&self) -> (u64, u64) {
        let before = self.clock.now() - RETENTION;
        let pairings = self
            .store
            .delete_expired_pairings(before)
            .await
            .inspect_err(|error| tracing::warn!(%error, "relay pairing purge failed"))
            .unwrap_or(0);
        let grants = self
            .store
            .delete_expired_grants(before)
            .await
            .inspect_err(|error| tracing::warn!(%error, "relay mobile grant purge failed"))
            .unwrap_or(0);
        (pairings, grants)
    }
}
