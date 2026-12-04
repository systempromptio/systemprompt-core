//! Candidate reads for member session classifiers: unclassified sessions
//! by user-agent substring and by an empty or templated user agent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::SessionId;

use super::SessionRepository;
use crate::Result;
use crate::contract::{CandidateWindow, SessionCandidate};

fn like_pattern(needle: &str) -> String {
    let mut pattern = String::with_capacity(needle.len() + 2);
    pattern.push('%');
    for ch in needle.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

macro_rules! candidate {
    ($row:expr) => {
        SessionCandidate {
            session_id: $row.session_id,
            user_agent: $row.user_agent,
            fingerprint_hash: $row.fingerprint_hash,
            ip_address: $row.ip_address,
            started_at: $row.started_at,
        }
    };
}

impl SessionRepository {
    pub async fn list_candidates_by_user_agent(
        &self,
        needles: &[&str],
        window: CandidateWindow,
    ) -> Result<Vec<SessionCandidate>> {
        if needles.is_empty() {
            return Ok(Vec::new());
        }
        let patterns: Vec<String> = needles.iter().map(|n| like_pattern(n)).collect();
        let rows = sqlx::query!(
            "SELECT session_id AS \"session_id!: SessionId\", user_agent AS \
            \"user_agent?\", fingerprint_hash AS \"fingerprint_hash?\", ip_address AS \
            \"ip_address?\", started_at AS \"started_at!\" FROM user_sessions WHERE \
            is_human_traffic(is_bot, is_ai_crawler, is_scanner, is_behavioral_bot) AND \
            started_at >= NOW() - make_interval(days => $1) AND user_agent LIKE ANY($2) \
            ORDER BY started_at DESC LIMIT $3",
            i32::from(window.days()),
            &patterns,
            i64::from(window.limit())
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| candidate!(r)).collect())
    }

    pub async fn list_candidates_with_templated_user_agent(
        &self,
        window: CandidateWindow,
    ) -> Result<Vec<SessionCandidate>> {
        let rows = sqlx::query!(
            "SELECT session_id AS \"session_id!: SessionId\", user_agent AS \
            \"user_agent?\", fingerprint_hash AS \"fingerprint_hash?\", ip_address AS \
            \"ip_address?\", started_at AS \"started_at!\" FROM user_sessions WHERE \
            is_human_traffic(is_bot, is_ai_crawler, is_scanner, is_behavioral_bot) AND \
            started_at >= NOW() - make_interval(days => $1) AND (user_agent = '' OR \
            user_agent LIKE '{%') ORDER BY started_at DESC LIMIT $2",
            i32::from(window.days()),
            i64::from(window.limit())
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| candidate!(r)).collect())
    }
}
