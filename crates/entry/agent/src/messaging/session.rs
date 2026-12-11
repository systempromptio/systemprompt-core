//! The sessions the A2A leg presents to an agent.
//!
//! The agent process attests every bearer's `session_id` claim against an
//! active session row, so a turn must carry a session the server issued.
//! [`UserSessions`] issues one per user through the sealed
//! [`SessionIssuer`](systemprompt_traits::SessionIssuer), with source `api`
//! (a programmatic session, not a browser one), and presents it on that
//! user's later turns for as long as the issuer still attests it active; an
//! ended, revoked or expired session is replaced by a fresh one. A leg holds
//! at most one session per user, never one per turn, so turns do not
//! accumulate rows: a held session lapses at the issuer's access-token
//! lifetime and is swept with every other expired session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use systemprompt_identifiers::{SessionId, SessionSource, UserId};
use systemprompt_traits::{DynSessionIssuer, SessionAnalytics};

use super::MessagingError;

const ATTESTATION_ROUTE: &str = "agent.a2a_leg";

/// The server-issued sessions one A2A leg presents, at most one per user.
pub struct UserSessions {
    issuer: DynSessionIssuer,
    held: Mutex<HashMap<UserId, SessionId>>,
}

impl std::fmt::Debug for UserSessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserSessions").finish_non_exhaustive()
    }
}

impl UserSessions {
    #[must_use]
    pub fn new(issuer: DynSessionIssuer) -> Self {
        Self {
            issuer,
            held: Mutex::new(HashMap::new()),
        }
    }

    pub async fn session_for(&self, user_id: &UserId) -> Result<SessionId, MessagingError> {
        let held = self.held().get(user_id).cloned();
        if let Some(session_id) = held
            && self
                .issuer
                .attest(&session_id, user_id, ATTESTATION_ROUTE)
                .await
                .is_ok()
        {
            return Ok(session_id);
        }
        let issued = self
            .issuer
            .issue_for_user(user_id, &SessionAnalytics::default(), SessionSource::Api)
            .await
            .map_err(MessagingError::Session)?;
        self.held().insert(user_id.clone(), issued.clone());
        Ok(issued)
    }

    fn held(&self) -> MutexGuard<'_, HashMap<UserId, SessionId>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
