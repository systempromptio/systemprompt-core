//! A device's side of its local sessions on the instance: the control queued
//! for it after a cursor, its acknowledgement, and its presence.
//!
//! Both are refused, as an upload is, unless the instance admits device
//! sessions. Every read and acknowledgement names the device and the user it
//! belongs to, and reaches only commands of that user's records for that
//! device. Each
//! read records the device as heard from, so a device that polls its queue is
//! shown online even while it publishes nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DeviceId, UserId};
use systemprompt_models::sessions::{ControlAck, ControlBatch, ControlEnvelope};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::SessionService;
use super::convert::cursor_of;

const CONTROL_PAGE: i64 = 100;

/// The calling device and the user its credential belongs to, as the
/// extraction layer verified them.
#[derive(Debug, Clone, Copy)]
pub struct PublishingDevice<'a> {
    pub owner: &'a UserId,
    pub device_id: &'a DeviceId,
}

impl SessionService {
    pub async fn device_controls(
        &self,
        device: PublishingDevice<'_>,
        after: Option<u64>,
    ) -> SessionsResult<ControlBatch> {
        self.admitted()?;
        self.device_heard(device).await?;
        let after = match after {
            Some(seq) => i64::try_from(seq)
                .map_err(|_overflow| SessionsError::CursorOutOfRange { position: seq })?,
            None => -1,
        };
        let stored = self
            .repo
            .update_controls_delivered(device.device_id, device.owner, after, CONTROL_PAGE)
            .await?;
        let commands = stored
            .into_iter()
            .map(|row| {
                Ok(ControlEnvelope {
                    seq: cursor_of(row.seq)?.0,
                    context_id: row.context_id,
                    device_id: device.device_id.clone(),
                    command: serde_json::from_value(row.command)?,
                    sent_by: row.sent_by,
                    created_at: row.created_at,
                    expires_at: row.expires_at,
                })
            })
            .collect::<SessionsResult<Vec<_>>>()?;
        Ok(ControlBatch { commands })
    }

    pub async fn acknowledge_controls(
        &self,
        device: PublishingDevice<'_>,
        ack: ControlAck,
    ) -> SessionsResult<u64> {
        self.admitted()?;
        self.device_heard(device).await?;
        let through =
            i64::try_from(ack.through).map_err(|_overflow| SessionsError::CursorOutOfRange {
                position: ack.through,
            })?;
        self.repo
            .update_controls_acknowledged(device.device_id, device.owner, through)
            .await
    }

    pub(super) const fn admitted(&self) -> SessionsResult<()> {
        if self.admits_device_sessions {
            Ok(())
        } else {
            Err(SessionsError::PublishNotAdmitted)
        }
    }

    async fn device_heard(&self, device: PublishingDevice<'_>) -> SessionsResult<()> {
        let mut conn = self.repo.pool().acquire().await?;
        SessionRepository::update_device_seen(&mut conn, device.device_id, device.owner).await
    }
}
