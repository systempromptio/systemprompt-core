//! Typed candidate reads a [`SessionClassifier`](super::SessionClassifier)
//! judges from, so a member never reads `user_sessions` itself.
//!
//! Every read returns only sessions `is_human_traffic()` still passes (no
//! bot, AI-crawler, scanner or behavioural verdict yet), started inside the
//! window, newest first and at most the window's limit.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::SessionId;

use super::SessionClassifierError;
use crate::SessionRepository;

/// The bounds of a candidate read: sessions started in the last `days`
/// days, at most `limit` of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateWindow {
    days: u16,
    limit: u32,
}

impl CandidateWindow {
    #[must_use]
    pub const fn new(days: u16, limit: u32) -> Self {
        Self { days, limit }
    }

    #[must_use]
    pub const fn days(self) -> u16 {
        self.days
    }

    #[must_use]
    pub const fn limit(self) -> u32 {
        self.limit
    }
}

/// One unclassified session and the fields a classifier judges it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCandidate {
    pub session_id: SessionId,
    pub user_agent: Option<String>,
    pub fingerprint_hash: Option<String>,
    pub ip_address: Option<String>,
    pub started_at: DateTime<Utc>,
}

/// The candidate reads a classifier is given over core's sessions.
#[derive(Debug, Clone)]
pub struct SessionCandidates {
    repo: SessionRepository,
}

fn unavailable<E: std::error::Error + Send + Sync + 'static>(e: E) -> SessionClassifierError {
    SessionClassifierError::Unavailable(Box::new(e))
}

impl SessionCandidates {
    #[must_use]
    pub const fn new(repo: SessionRepository) -> Self {
        Self { repo }
    }

    pub async fn by_user_agent(
        &self,
        needles: &[&str],
        window: CandidateWindow,
    ) -> Result<Vec<SessionCandidate>, SessionClassifierError> {
        self.repo
            .list_candidates_by_user_agent(needles, window)
            .await
            .map_err(unavailable)
    }

    pub async fn with_templated_user_agent(
        &self,
        window: CandidateWindow,
    ) -> Result<Vec<SessionCandidate>, SessionClassifierError> {
        self.repo
            .list_candidates_with_templated_user_agent(window)
            .await
            .map_err(unavailable)
    }
}
