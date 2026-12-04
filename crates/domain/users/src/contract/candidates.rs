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
use systemprompt_database::DbPool;
use systemprompt_identifiers::SessionId;
use systemprompt_traits::JobContext;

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

/// A fingerprint seen on at least `min_sessions` sessions in the window, of
/// which at least `min_distinct_ip_percent` percent came from distinct IPs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FingerprintRotation {
    min_sessions: u32,
    min_distinct_ip_percent: u8,
}

impl FingerprintRotation {
    #[must_use]
    pub const fn new(min_sessions: u32, min_distinct_ip_percent: u8) -> Self {
        let percent = if min_distinct_ip_percent > 100 {
            100
        } else {
            min_distinct_ip_percent
        };
        Self {
            min_sessions,
            min_distinct_ip_percent: percent,
        }
    }

    #[must_use]
    pub const fn min_sessions(self) -> u32 {
        self.min_sessions
    }

    #[must_use]
    pub const fn min_distinct_ip_percent(self) -> u8 {
        self.min_distinct_ip_percent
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
    pub fn new(db: &DbPool) -> Self {
        Self {
            repo: SessionRepository::new(db),
        }
    }

    pub fn from_context(ctx: &JobContext) -> Result<Self, SessionClassifierError> {
        let db = ctx.get::<DbPool>().map_err(unavailable)?;
        Ok(Self::new(db))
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

    pub async fn by_fingerprint_rotation(
        &self,
        rotation: FingerprintRotation,
        window: CandidateWindow,
    ) -> Result<Vec<SessionCandidate>, SessionClassifierError> {
        self.repo
            .list_candidates_by_fingerprint_rotation(rotation, window)
            .await
            .map_err(unavailable)
    }
}
