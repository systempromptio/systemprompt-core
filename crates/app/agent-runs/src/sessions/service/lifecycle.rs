//! The `Remote` lifecycle of a session record: a finished turn released
//! under the record lock, a released session claimed back for its next
//! message within the per-user cap, a released session ended, and the turn
//! the next message opens.
//!
//! A release, a re-launch claim and an end each move the state only from the
//! one it read, so exactly one of them wins for a record. A released session
//! is not an end: its grants stay until the record reaches a terminal state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{ContextId, InstanceId, UserId};
use systemprompt_models::sessions::{SessionState, TurnIndex};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::super::repository::records::ClaimedRecord;
use super::convert::{state_str, turn_of};
use super::{SessionService, summary_of};

const RELEASED: &str = "released";

#[derive(Debug, Clone)]
pub(crate) enum RelaunchClaim {
    Claimed(ClaimedRecord),
    AtLimit { active: i64 },
    NotReleased { live: bool },
    OtherNode,
}

impl SessionService {
    pub(crate) async fn release<F>(
        &self,
        context_id: &ContextId,
        node_id: &InstanceId,
        before_commit: F,
    ) -> SessionsResult<bool>
    where
        F: FnOnce() + Send,
    {
        let mut tx = self.repo.pool().begin().await?;
        SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        let released = SessionRepository::update_released(&mut tx, context_id, node_id).await?;
        if released {
            before_commit();
        }
        tx.commit().await?;
        Ok(released)
    }

    pub(crate) async fn claim_relaunch(
        &self,
        context_id: &ContextId,
        owner: &UserId,
        node_id: &InstanceId,
        limit: u32,
    ) -> SessionsResult<RelaunchClaim> {
        let mut tx = self.repo.pool().begin().await?;
        SessionRepository::lock_owner_starts(&mut tx, owner).await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .filter(|locked| locked.user_id == *owner)
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if locked.state != RELEASED {
            let live = locked.state == state_str(SessionState::Running)
                || locked.state == state_str(SessionState::AwaitingApproval);
            return Ok(RelaunchClaim::NotReleased { live });
        }
        let active = SessionRepository::count_active_remote(&mut tx, owner).await?;
        if active >= i64::from(limit) {
            return Ok(RelaunchClaim::AtLimit { active });
        }
        let Some(claimed) =
            SessionRepository::update_claimed_relaunch(&mut tx, context_id, owner, node_id).await?
        else {
            return Ok(RelaunchClaim::OtherNode);
        };
        tx.commit().await?;
        Ok(RelaunchClaim::Claimed(claimed))
    }

    pub(crate) async fn end_released(
        &self,
        context_id: &ContextId,
        state: SessionState,
    ) -> SessionsResult<Option<serde_json::Value>> {
        let mut tx = self.repo.pool().begin().await?;
        let workspace =
            SessionRepository::update_ended_released(&mut tx, context_id, state_str(state)).await?;
        if workspace.is_some() {
            SessionRepository::update_grants_expired(&mut tx, context_id).await?;
        }
        tx.commit().await?;
        Ok(workspace)
    }

    pub async fn next_turn(&self, context_id: &ContextId) -> SessionsResult<TurnIndex> {
        let mut conn = self.repo.pool().acquire().await?;
        let (_, turn) = SessionRepository::find_next_position(&mut conn, context_id).await?;
        Ok(turn_of(turn.saturating_add(1)))
    }

    pub async fn list_released_before(
        &self,
        node_id: &InstanceId,
        before: DateTime<Utc>,
        limit: i64,
    ) -> SessionsResult<Vec<(ContextId, UserId)>> {
        self.repo.list_released_before(node_id, before, limit).await
    }

    pub async fn record_state(
        &self,
        context_id: &ContextId,
    ) -> SessionsResult<Option<SessionState>> {
        self.repo
            .find_session(context_id)
            .await?
            .map(|row| summary_of(&row).map(|summary| summary.state))
            .transpose()
    }
}
