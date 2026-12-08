//! Controls a client sends a session: queued for the device that runs it,
//! handed to the runtime that runs it here, or, for a released `Remote`
//! session, answered `Released` so the caller re-launches or ends it; and
//! the state and grants the runtime reports back.
//!
//! A steer whose message id the device's queue already holds for the session
//! is not queued again (`AlreadyQueued`), so a client retry reaches the
//! device once. A steer that expired before any read of the device returned
//! it is queued again by that retry (`Queued`), under a new number.
//!
//! A control for a session the instance runs is handed to the runtime while
//! the record is still locked, so it is serialised against the end of the
//! session's turn: it reaches the role's channel before the turn is decided,
//! or it finds the session released. A session the instance runs that is
//! neither running nor awaiting approval takes no control, and neither does
//! a sub-task's child session (`ChildSession`): it is steered through its
//! parent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::{ClientControl, DeviceControl, SessionState};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::super::repository::control::NewControl;
use super::super::repository::records::LockedRecord;
use super::super::runtime::SessionRuntimeError;
use super::convert::{cursor_of, instance_kept, is_live, state_str};
use super::{CONTROL_TTL, ControlDelivery, Handoff, Routed, SessionService};

impl SessionService {
    pub async fn send_control(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        control: ClientControl,
    ) -> SessionsResult<ControlDelivery> {
        let mut tx = self.repo.pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .filter(|locked| locked.user_id == *owner)
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if locked.parent_context_id.is_some() {
            return Err(SessionsError::ChildSession(context_id.clone()));
        }
        if instance_kept(&locked.provenance) && self.runtime.is_none() {
            return Err(SessionsError::RuntimeUnavailable(context_id.clone()));
        }
        if locked.state == state_str(SessionState::Released) {
            return Ok(ControlDelivery::Released);
        }
        if instance_kept(&locked.provenance) && !is_live(&locked.state) {
            return Err(SessionRuntimeError::NotRunning(context_id.clone()).into());
        }
        let routed = self
            .route_in_tx(
                &mut tx,
                context_id,
                &locked,
                DeviceControl::from(control),
                Some(owner),
            )
            .await?;
        let delivery = match routed {
            Routed::Queued(delivery) => delivery,
            Routed::Handoff(handoff) => {
                self.hand_off(handoff, true).await?;
                ControlDelivery::HandedToRuntime
            },
        };
        tx.commit().await?;
        Ok(delivery)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one transaction step over the locked session record: the connection, the record and the command are each a distinct input"
    )]
    pub(crate) async fn route_in_tx(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        locked: &LockedRecord,
        command: DeviceControl,
        sent_by: Option<&UserId>,
    ) -> SessionsResult<Routed> {
        let Some(device_id) = locked.device_id.as_ref() else {
            return Ok(Routed::Handoff(Handoff {
                context_id: context_id.clone(),
                command,
                sent_by: sent_by.cloned(),
            }));
        };
        let kind = command.kind();
        let value = serde_json::to_value(&command)?;
        let expires_at = Utc::now() + CONTROL_TTL;
        let queued = SessionRepository::insert_control(
            conn,
            NewControl {
                device_id,
                context_id,
                kind,
                command: &value,
                sent_by,
                expires_at,
            },
        )
        .await?;
        let Some(queued) = queued else {
            return Ok(Routed::Queued(ControlDelivery::AlreadyQueued));
        };
        Ok(Routed::Queued(ControlDelivery::Queued {
            seq: cursor_of(queued.seq)?.0,
            expires_at,
        }))
    }

    pub(crate) async fn hand_off(&self, handoff: Handoff, required: bool) -> SessionsResult<()> {
        let Some(runtime) = &self.runtime else {
            if required {
                return Err(SessionsError::RuntimeUnavailable(handoff.context_id));
            }
            tracing::debug!(
                context_id = %handoff.context_id,
                "no session runtime on this node; the decision is read from the approval store"
            );
            return Ok(());
        };
        match runtime
            .deliver(
                &handoff.context_id,
                handoff.command,
                handoff.sent_by.as_ref(),
            )
            .await
        {
            Ok(()) => Ok(()),
            Err(error) if required => Err(error.into()),
            Err(error) => {
                tracing::warn!(
                    context_id = %handoff.context_id,
                    %error,
                    "the session runtime did not take a recorded decision"
                );
                Ok(())
            },
        }
    }

    pub async fn update_state(
        &self,
        context_id: &ContextId,
        state: SessionState,
    ) -> SessionsResult<()> {
        let mut conn = self.repo.pool().acquire().await?;
        SessionRepository::update_state(&mut conn, context_id, state_str(state)).await?;
        if matches!(
            state,
            SessionState::Completed | SessionState::Cancelled | SessionState::Failed
        ) {
            SessionRepository::update_grants_expired(&mut conn, context_id).await?;
        }
        Ok(())
    }

    pub async fn tool_granted(&self, context_id: &ContextId, tool: &str) -> SessionsResult<bool> {
        self.repo.find_grant(context_id, tool).await
    }
}
