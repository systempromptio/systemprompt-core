//! How [`SessionService`] creates a session record, capped or not.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_agent::repository::ContextRepository;
use systemprompt_models::sessions::{
    SessionCursor, SessionCustomEvent, SessionEvent, SessionOpenedPayload, SessionProvenance,
    TurnIndex,
};

use super::convert::{cursor_of, custom_event, isolation_str, pending_event, provenance_str};
use super::{CappedStart, NewSession, Opening, SessionService};
use crate::sessions::error::SessionsResult;
use crate::sessions::repository::{NewSessionRecord, SessionRepository};

impl SessionService {
    pub async fn create(&self, session: NewSession<'_>) -> SessionsResult<bool> {
        let mut tx = self.repo.pool().begin().await?;
        let created = self.create_in_tx(&mut tx, session).await?;
        tx.commit().await?;
        Ok(created)
    }

    pub async fn create_capped(
        &self,
        session: NewSession<'_>,
        limit: u32,
        opening: Opening<'_>,
    ) -> SessionsResult<CappedStart> {
        let mut tx = self.repo.pool().begin().await?;
        SessionRepository::lock_owner_starts(&mut tx, session.owner).await?;
        if let Some(started) =
            SessionRepository::find_started_by_key(&mut tx, session.owner, opening.key).await?
        {
            return Ok(CappedStart::Retried(started));
        }
        let active = SessionRepository::count_active_remote(&mut tx, session.owner).await?;
        if active >= i64::from(limit) {
            return Ok(CappedStart::AtLimit { active });
        }
        let context_id = session.context_id;
        let owner = session.owner;
        let created = self.create_in_tx(&mut tx, session).await?;
        if created {
            let (next, _) = SessionRepository::find_next_position(&mut tx, context_id).await?;
            let mut pending = Vec::with_capacity(opening.events.len());
            for (offset, event) in opening.events.into_iter().enumerate() {
                pending.push(pending_event(&SessionEvent {
                    seq: cursor_of(next + i64::try_from(offset).unwrap_or(i64::MAX))?,
                    turn: opening.turn,
                    event,
                })?);
            }
            self.record(&mut tx, context_id, &pending).await?;
            if let Some(title) = opening.title.as_deref() {
                SessionRepository::update_opening_title(&mut tx, context_id, title).await?;
                ContextRepository::update_session_context_name(&mut tx, context_id, owner, title)
                    .await?;
            }
        }
        tx.commit().await?;
        Ok(if created {
            CappedStart::Created
        } else {
            CappedStart::Exists
        })
    }

    pub(super) async fn create_in_tx(
        &self,
        tx: &mut PgConnection,
        session: NewSession<'_>,
    ) -> SessionsResult<bool> {
        let workspace = serde_json::to_value(session.workspace)?;
        let (device_id, schedule_id) = match session.provenance {
            SessionProvenance::Instance => (None, None),
            SessionProvenance::Device { device_id } => (Some(device_id), None),
            SessionProvenance::Schedule { schedule_id } => (None, Some(schedule_id)),
        };
        let created = SessionRepository::insert_record(
            &mut *tx,
            NewSessionRecord {
                context_id: session.context_id,
                user_id: session.owner,
                agent: session.agent,
                mode: session.mode.as_str(),
                provenance: provenance_str(session.provenance),
                device_id,
                isolation: session.isolation.map(isolation_str),
                workspace: &workspace,
                node_id: session.node_id,
                schedule_id,
                model: session.model,
                effort: session.effort,
            },
        )
        .await?;
        if created {
            ContextRepository::ensure_session_context(
                &mut *tx,
                session.context_id,
                session.owner,
                session.agent.as_str(),
            )
            .await?;
        }
        if created && !session.provenance.is_device_reported() {
            let opened = custom_event(&SessionCustomEvent::SessionOpened(SessionOpenedPayload {
                mode: session.mode,
                provenance: session.provenance.clone(),
                agent: Some(session.agent.clone()),
            }))?;
            let event = SessionEvent {
                seq: SessionCursor(0),
                turn: TurnIndex(0),
                event: opened,
            };
            self.record(tx, session.context_id, &[pending_event(&event)?])
                .await?;
        }
        Ok(created)
    }
}
