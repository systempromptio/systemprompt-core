//! Windowed page-view aggregates over `engagement_events`.
//!
//! A page view is an event with `time_on_page_ms > 0`; time on page is
//! capped at ten minutes so one tab left open does not move an average.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_models::analytics::TimeBucket;

use super::EngagementRepository;
use crate::Result;

/// The events one aggregate covers: `[since, until)`, optionally only the
/// named pages.
#[derive(Debug, Clone)]
pub struct EngagementFilter {
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub page_urls: Option<Vec<String>>,
}

/// `sessions` counts every session with an event, `engaged_sessions` only
/// those with a page view.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EngagementTotals {
    pub page_views: i64,
    pub sessions: i64,
    pub engaged_sessions: i64,
    pub avg_time_ms: f64,
    pub avg_scroll_depth: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageEngagement {
    pub page_url: String,
    pub page_views: i64,
    pub sessions: i64,
    pub avg_time_ms: f64,
}

/// One bucket of page views; `page_url` is empty unless the series is split
/// by page.
#[derive(Debug, Clone, PartialEq)]
pub struct EngagementSeriesPoint {
    pub bucket_start: DateTime<Utc>,
    pub page_url: String,
    pub page_views: i64,
    pub sessions: i64,
    pub avg_time_ms: f64,
}

impl EngagementRepository {
    pub async fn totals(&self, filter: &EngagementFilter) -> Result<EngagementTotals> {
        Ok(sqlx::query_as!(
            EngagementTotals,
            r#"
            SELECT COUNT(*) FILTER (WHERE time_on_page_ms > 0)::bigint AS "page_views!",
                   COUNT(DISTINCT session_id)::bigint AS "sessions!",
                   COUNT(DISTINCT session_id) FILTER (WHERE time_on_page_ms > 0)::bigint
                       AS "engaged_sessions!",
                   COALESCE(AVG(LEAST(time_on_page_ms, 600000))
                       FILTER (WHERE time_on_page_ms > 0), 0)::float8 AS "avg_time_ms!",
                   COALESCE(AVG(max_scroll_depth)
                       FILTER (WHERE time_on_page_ms > 0), 0)::float8 AS "avg_scroll_depth!"
            FROM engagement_events
            WHERE created_at >= $1 AND created_at < $2
              AND ($3::text[] IS NULL OR page_url = ANY($3))
            "#,
            filter.since,
            filter.until,
            filter.page_urls.as_deref(),
        )
        .fetch_one(&*self.pool)
        .await?)
    }

    pub async fn pages(
        &self,
        filter: &EngagementFilter,
        limit: i64,
    ) -> Result<Vec<PageEngagement>> {
        Ok(sqlx::query_as!(
            PageEngagement,
            r#"
            SELECT page_url,
                   COUNT(*)::bigint AS "page_views!",
                   COUNT(DISTINCT session_id)::bigint AS "sessions!",
                   COALESCE(AVG(LEAST(time_on_page_ms, 600000)), 0)::float8 AS "avg_time_ms!"
            FROM engagement_events
            WHERE created_at >= $1 AND created_at < $2 AND time_on_page_ms > 0
              AND ($3::text[] IS NULL OR page_url = ANY($3))
            GROUP BY page_url
            ORDER BY COUNT(*) DESC, page_url
            LIMIT $4
            "#,
            filter.since,
            filter.until,
            filter.page_urls.as_deref(),
            limit,
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn series(
        &self,
        filter: &EngagementFilter,
        bucket: TimeBucket,
        by_page: bool,
    ) -> Result<Vec<EngagementSeriesPoint>> {
        Ok(sqlx::query_as!(
            EngagementSeriesPoint,
            r#"
            SELECT date_trunc($4::text, created_at) AS "bucket_start!",
                   CASE WHEN $5::bool THEN page_url ELSE '' END AS "page_url!",
                   COUNT(*)::bigint AS "page_views!",
                   COUNT(DISTINCT session_id)::bigint AS "sessions!",
                   COALESCE(AVG(LEAST(time_on_page_ms, 600000)), 0)::float8 AS "avg_time_ms!"
            FROM engagement_events
            WHERE created_at >= $1 AND created_at < $2 AND time_on_page_ms > 0
              AND ($3::text[] IS NULL OR page_url = ANY($3))
            GROUP BY 1, 2
            ORDER BY 1, 2
            "#,
            filter.since,
            filter.until,
            filter.page_urls.as_deref(),
            bucket.as_str(),
            by_page,
        )
        .fetch_all(&*self.pool)
        .await?)
    }
}
