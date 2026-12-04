//! The session counts of the analytics overview.
//!
//! [`OverviewAnalyticsRepository`] reads the overview's session figures from
//! the analytics-owned traffic views; the aggregate and series read human
//! sessions that made at least one request from the hourly write-time rollup
//! `session_dimension_rollup_hourly` over an [`HourWindow`], optionally split
//! by a [`SessionDimension`]; [`DailyTraffic`] adds distinct
//! visitors (by fingerprint, else session), bounced sessions (at most one
//! engagement event) and engagement page views per UTC day. The conversation,
//! agent, request, tool and cost figures belong to the members that own those
//! views and are read through their report ports
//! (`systemprompt_traits::usage_reports`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::{AnalyticsError, Result};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use sqlx::PgPool;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_models::analytics::TimeBucket;

/// A column a session aggregate or series splits by. `Source` is the raw
/// referrer source (empty for none); `Country` and `Device` read
/// `Unknown` when unset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionDimension {
    Source,
    Country,
    Device,
}

impl SessionDimension {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Country => "country",
            Self::Device => "device",
        }
    }
}

/// A window of whole UTC hours, `[start, end)`.
///
/// It is the only unit the session rollup answers in, so a caller chooses how
/// an arbitrary window becomes one. [`HourWindow::exact`] refuses a bound that
/// is not on the hour; [`HourWindow::covering`] widens a window to every hour
/// it touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourWindow {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
}

impl HourWindow {
    pub fn exact(start: DateTime<Utc>, end: DateTime<Utc>) -> Result<Self> {
        if floor_hour(start) != start || floor_hour(end) != end {
            return Err(AnalyticsError::invalid_argument(
                "window",
                "an exact hour window starts and ends on the hour",
            ));
        }
        Self::ordered(start, end)
    }

    pub fn covering(since: DateTime<Utc>, until: DateTime<Utc>) -> Result<Self> {
        let start = floor_hour(since);
        let floor = floor_hour(until);
        let end = if floor == until {
            until
        } else {
            floor
                .checked_add_signed(TimeDelta::hours(1))
                .ok_or_else(|| {
                    AnalyticsError::invalid_argument("window", "the window ends past the last hour")
                })?
        };
        Self::ordered(start, end)
    }

    fn ordered(start: DateTime<Utc>, end: DateTime<Utc>) -> Result<Self> {
        if end < start {
            return Err(AnalyticsError::invalid_argument(
                "window",
                "the window ends before it starts",
            ));
        }
        Ok(Self { start, end })
    }

    #[must_use]
    pub const fn start(&self) -> DateTime<Utc> {
        self.start
    }

    #[must_use]
    pub const fn end(&self) -> DateTime<Utc> {
        self.end
    }
}

fn floor_hour(at: DateTime<Utc>) -> DateTime<Utc> {
    at - TimeDelta::seconds(at.timestamp().rem_euclid(3600))
        - TimeDelta::nanoseconds(i64::from(at.timestamp_subsec_nanos()))
}

/// The sessions of one key in an [`HourWindow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCount {
    pub key: String,
    pub sessions: i64,
}

/// One bucket of a session series over an [`HourWindow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSeriesPoint {
    pub bucket_start: DateTime<Utc>,
    pub key: String,
    pub sessions: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyTraffic {
    pub day: NaiveDate,
    pub sessions: i64,
    pub unique_visitors: i64,
    pub bounced_sessions: i64,
    pub page_views: i64,
}

#[derive(Debug)]
pub struct OverviewAnalyticsRepository {
    pool: Arc<PgPool>,
}

impl OverviewAnalyticsRepository {
    pub fn new(db: &DbPool) -> Self {
        let pool = db.pool();
        Self { pool }
    }

    pub async fn get_active_session_count(&self, since: DateTime<Utc>) -> Result<i64> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*)::bigint as "count!"
            FROM report_clean_traffic
            WHERE ended_at IS NULL
              AND last_activity_at >= $1            "#,
            since
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(count)
    }

    pub async fn get_total_session_count(
        &self,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<i64> {
        let count = sqlx::query_scalar!(
            r#"SELECT COUNT(*)::bigint as "count!" FROM report_clean_traffic WHERE started_at >= $1 AND started_at < $2"#,
            start,
            end
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(count)
    }

    pub async fn session_aggregate(
        &self,
        window: HourWindow,
        by: Option<SessionDimension>,
        limit: i64,
    ) -> Result<Vec<SessionCount>> {
        Ok(sqlx::query_as!(
            SessionCount,
            r#"
            SELECT dimension_key AS "key!", SUM(sessions)::bigint AS "sessions!"
            FROM session_dimension_rollup_hourly
            WHERE dimension = COALESCE($3::text, 'all')
              AND bucket >= $1 AND bucket < $2
            GROUP BY 1
            HAVING SUM(sessions) > 0
            ORDER BY 2 DESC, 1
            LIMIT $4
            "#,
            window.start(),
            window.end(),
            by.map(SessionDimension::as_str),
            limit
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn session_series(
        &self,
        window: HourWindow,
        bucket: TimeBucket,
        by: Option<SessionDimension>,
    ) -> Result<Vec<SessionSeriesPoint>> {
        Ok(sqlx::query_as!(
            SessionSeriesPoint,
            r#"
            SELECT date_trunc($3::text, bucket) AS "bucket_start!",
                   dimension_key AS "key!",
                   SUM(sessions)::bigint AS "sessions!"
            FROM session_dimension_rollup_hourly
            WHERE dimension = COALESCE($4::text, 'all')
              AND bucket >= $1 AND bucket < $2
            GROUP BY 1, 2
            HAVING SUM(sessions) > 0
            ORDER BY 1, 3 DESC, 2
            "#,
            window.start(),
            window.end(),
            bucket.as_str(),
            by.map(SessionDimension::as_str)
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn list_daily_traffic(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<DailyTraffic>> {
        Ok(sqlx::query_as!(
            DailyTraffic,
            r#"
            SELECT (t.started_at AT TIME ZONE 'UTC')::date AS "day!",
                   COUNT(*)::bigint AS "sessions!",
                   COUNT(DISTINCT COALESCE(t.fingerprint_hash, t.session_id))::bigint
                       AS "unique_visitors!",
                   COUNT(*) FILTER (WHERE e.page_views <= 1)::bigint AS "bounced_sessions!",
                   COALESCE(SUM(e.page_views), 0)::bigint AS "page_views!"
            FROM report_clean_traffic t
            CROSS JOIN LATERAL (
                SELECT COUNT(*)::bigint AS page_views
                FROM engagement_events ee
                WHERE ee.session_id = t.session_id
            ) e
            WHERE t.started_at >= $1 AND t.started_at < $2 AND t.request_count > 0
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
