//! The attestation a hosted MCP server repeats while an event stream is open.
//!
//! [`AccountLiveness`] answers from the same rows the API edge checked when
//! the stream opened: the account exists and is active, and the session the
//! caller's credential belongs to is still active and still that account's.
//! A session row that names no owner does not attest anyone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{SessionId, UserId};
use systemprompt_traits::{BoxedSource, CallerLiveness, LiveCaller};
use systemprompt_users::{SessionRepository, UserRepository};

#[derive(Debug, Clone)]
pub struct AccountLiveness {
    users: Arc<UserRepository>,
    sessions: SessionRepository,
}

impl AccountLiveness {
    pub const fn new(users: Arc<UserRepository>, sessions: SessionRepository) -> Self {
        Self { users, sessions }
    }
}

#[async_trait]
impl CallerLiveness for AccountLiveness {
    async fn attest(
        &self,
        user: &UserId,
        session: &SessionId,
    ) -> Result<Option<LiveCaller>, BoxedSource> {
        let Some(account) = self.users.find_by_id(user).await? else {
            return Ok(None);
        };
        if !account.is_active() {
            return Ok(None);
        }
        let Some(active) = self.sessions.find_active_by_id(session).await? else {
            return Ok(None);
        };
        Ok((active.user_id.as_ref() == Some(user)).then(|| LiveCaller {
            service_account: account.is_service_account(),
        }))
    }
}
