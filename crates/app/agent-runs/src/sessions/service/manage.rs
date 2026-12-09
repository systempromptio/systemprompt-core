//! What an owner changes on a session's record: its title, whether it is
//! archived, and deleting it once it is no longer live. A rename names the
//! session's context with it, in one transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent::repository::ContextRepository;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::SessionSummary;

use super::super::error::{MAX_SESSION_TITLE_LEN, SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::SessionService;

impl SessionService {
    pub async fn rename(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        title: &str,
    ) -> SessionsResult<SessionSummary> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > MAX_SESSION_TITLE_LEN {
            return Err(SessionsError::InvalidTitle);
        }
        let mut tx = self.repo.pool().begin().await?;
        let changed = SessionRepository::update_title(&mut tx, context_id, owner, title).await?;
        if changed {
            ContextRepository::update_session_context_name(&mut tx, context_id, owner, title)
                .await?;
        }
        tx.commit().await?;
        self.changed(owner, context_id, changed).await
    }

    pub async fn set_archived(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        archived: bool,
    ) -> SessionsResult<SessionSummary> {
        let changed = self
            .repo
            .update_archived(context_id, owner, archived)
            .await?;
        self.changed(owner, context_id, changed).await
    }

    pub async fn delete(&self, owner: &UserId, context_id: &ContextId) -> SessionsResult<()> {
        self.owned(owner, context_id).await?;
        if self.repo.delete_ended_record(context_id, owner).await? {
            Ok(())
        } else {
            Err(SessionsError::SessionLive(context_id.clone()))
        }
    }

    async fn changed(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        changed: bool,
    ) -> SessionsResult<SessionSummary> {
        if !changed {
            return Err(SessionsError::SessionNotFound(context_id.clone()));
        }
        Ok(self.owned(owner, context_id).await?.summary)
    }
}
