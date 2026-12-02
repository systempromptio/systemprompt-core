//! Daily account activity: signups and logins per UTC day.
//!
//! A signup is a person account created that day (service accounts, bots,
//! scanners and temporary or deleted accounts excluded); a login is a
//! registered session started that day. Both are plain counts per day with
//! no report formatting.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, NaiveDate, Utc};

use crate::error::Result;
use crate::models::{AccountKind, UserStatus};
use crate::repository::UserRepository;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailySignups {
    pub day: NaiveDate,
    pub signups: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyLogins {
    pub day: NaiveDate,
    pub logins: i64,
    pub unique_users: i64,
}

impl UserRepository {
    pub async fn list_signups_per_day(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<DailySignups>> {
        Ok(sqlx::query_as!(
            DailySignups,
            r#"
            SELECT (created_at AT TIME ZONE 'UTC')::date AS "day!",
                   COUNT(*)::bigint AS "signups!"
            FROM users
            WHERE created_at >= $1 AND created_at < $2
              AND account_kind = $3
              AND status NOT IN ($4, $5)
              AND NOT is_bot AND NOT is_scanner
            GROUP BY 1
            ORDER BY 1
            "#,
            since,
            until,
            AccountKind::Person.as_str(),
            UserStatus::Deleted.as_str(),
            UserStatus::Temporary.as_str()
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn list_logins_per_day(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<DailyLogins>> {
        Ok(sqlx::query_as!(
            DailyLogins,
            r#"
            SELECT (started_at AT TIME ZONE 'UTC')::date AS "day!",
                   COUNT(*)::bigint AS "logins!",
                   COUNT(DISTINCT user_id)::bigint AS "unique_users!"
            FROM user_sessions
            WHERE started_at >= $1 AND started_at < $2
              AND user_type = 'registered'
              AND user_id IS NOT NULL
            GROUP BY 1
            ORDER BY 1
            "#,
            since,
            until
        )
        .fetch_all(&*self.pool)
        .await?)
    }
}
