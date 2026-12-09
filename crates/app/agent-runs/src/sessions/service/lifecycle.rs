//! The `Remote` lifecycle of a session record: a finished turn decided
//! under the record lock, a released session claimed back for its next
//! message within the per-user cap, a released session ended, and the turn
//! the next message opens.
//!
//! A finished turn's caller decides what the turn becomes while the record
//! is locked (`ReleaseDecision`: released to wait for the next message,
//! re-launched at once for messages already waiting, or ended in a state):
//! no control can be handed to the session
//! between the decision and its commit, so a message is either seen by the
//! decision or finds the state it commits. A release, a re-launch claim and
//! an end each move the state only from the one it read, so exactly one of
//! them wins for a record. A released session is not an end: its grants stay
//! until the record reaches a terminal state. A sub-task's child session is
//! opened as its own record under its parent (`open_child`), once, with its
//! context registered to the parent's owner in the same transaction; it is
//! never claimed for a re-launch.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_agent::repository::ContextRepository;
use systemprompt_identifiers::{ContextId, InstanceId, UserId};
use systemprompt_models::sessions::{SessionState, TurnIndex};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::super::repository::records::ClaimedRecord;
use super::convert::{is_live, state_str, turn_of};
use super::{SessionService, summary_of};

#[derive(Debug, Clone)]
pub(crate) enum RelaunchClaim {
    Claimed(ClaimedRecord),
    AtLimit { active: i64 },
    NotReleased { live: bool },
    OtherNode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReleaseDecision {
    Release,
    Relaunch,
    End(SessionState),
}

impl SessionService {
    pub async fn open_child(&self, parent: &ContextId, child: &ContextId) -> SessionsResult<bool> {
        let mut tx = self.repo.pool().begin().await?;
        let opened = SessionRepository::insert_child_record(&mut tx, parent, child).await?;
        if let Some((owner, agent)) = &opened {
            ContextRepository::ensure_session_context(&mut tx, child, owner, agent).await?;
        }
        tx.commit().await?;
        Ok(opened.is_some())
    }

    pub(crate) async fn release<F>(
        &self,
        context_id: &ContextId,
        node_id: &InstanceId,
        decide: F,
    ) -> SessionsResult<Option<ReleaseDecision>>
    where
        F: FnOnce() -> ReleaseDecision + Send,
    {
        let mut tx = self.repo.pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if !is_live(&locked.state) {
            return Ok(None);
        }
        let decision = decide();
        match decision {
            ReleaseDecision::Release => {
                SessionRepository::update_released(&mut tx, context_id, node_id).await?;
            },
            ReleaseDecision::Relaunch => {},
            ReleaseDecision::End(state) => {
                SessionRepository::update_state(&mut tx, context_id, state_str(state)).await?;
                SessionRepository::update_grants_expired(&mut tx, context_id).await?;
            },
        }
        tx.commit().await?;
        Ok(Some(decision))
    }

    pub(crate) async fn return_released(
        &self,
        context_id: &ContextId,
        node_id: &InstanceId,
    ) -> SessionsResult<bool> {
        let mut tx = self.repo.pool().begin().await?;
        let released = SessionRepository::update_released(&mut tx, context_id, node_id).await?;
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
        if locked.parent_context_id.is_some() {
            return Err(SessionsError::ChildSession(context_id.clone()));
        }
        if locked.state != state_str(SessionState::Released) {
            return Ok(RelaunchClaim::NotReleased {
                live: is_live(&locked.state),
            });
        }
        if locked.node_id.as_ref() != Some(node_id) {
            return Ok(RelaunchClaim::OtherNode);
        }
        let active = SessionRepository::count_active_remote(&mut tx, owner).await?;
        if active >= i64::from(limit) {
            return Ok(RelaunchClaim::AtLimit { active });
        }
        let Some(claimed) =
            SessionRepository::update_claimed_relaunch(&mut tx, context_id, owner, node_id).await?
        else {
            return Ok(RelaunchClaim::NotReleased { live: false });
        };
        tx.commit().await?;
        Ok(RelaunchClaim::Claimed(claimed))
    }

    pub(crate) async fn end_released(
        &self,
        context_id: &ContextId,
        state: SessionState,
        // JSON: the stored workspace column, returned for the caller to decode.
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

    pub async fn list_released_elsewhere_before(
        &self,
        node_id: &InstanceId,
        before: DateTime<Utc>,
        limit: i64,
    ) -> SessionsResult<Vec<ContextId>> {
        self.repo
            .list_released_elsewhere_before(node_id, before, limit)
            .await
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
