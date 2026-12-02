//! Reads and writes of `content_performance_metrics`, the per-content view
//! rollup an analytics job materialises.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContentId;

use super::ContentRepository;

/// One content item's rolled-up views, as the job computed them.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentPerformanceUpdate {
    pub content_id: ContentId,
    pub total_views: i32,
    pub unique_visitors: i32,
    pub avg_time_on_page_seconds: f64,
    pub views_last_7_days: i32,
    pub views_last_30_days: i32,
    pub trend_direction: Option<String>,
}

/// The trailing window a performance ranking reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformanceWindow {
    Last7Days,
    Last30Days,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContentPerformance {
    pub content_id: ContentId,
    pub title: String,
    pub views: i64,
    pub trend_direction: Option<String>,
    pub avg_time_on_page_seconds: f64,
}

impl ContentRepository {
    pub async fn upsert_performance(
        &self,
        update: &ContentPerformanceUpdate,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO content_performance_metrics (
                id, content_id, total_views, unique_visitors, avg_time_on_page_seconds,
                views_last_7_days, views_last_30_days, trend_direction
            )
            VALUES (gen_random_uuid()::text, $1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (content_id) DO UPDATE SET
                total_views = EXCLUDED.total_views,
                unique_visitors = EXCLUDED.unique_visitors,
                avg_time_on_page_seconds = EXCLUDED.avg_time_on_page_seconds,
                views_last_7_days = EXCLUDED.views_last_7_days,
                views_last_30_days = EXCLUDED.views_last_30_days,
                trend_direction = EXCLUDED.trend_direction,
                updated_at = CURRENT_TIMESTAMP
            "#,
            update.content_id.as_str(),
            update.total_views,
            update.unique_visitors,
            update.avg_time_on_page_seconds,
            update.views_last_7_days,
            update.views_last_30_days,
            update.trend_direction,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn list_top_performance(
        &self,
        window: PerformanceWindow,
        limit: i64,
    ) -> Result<Vec<ContentPerformance>, sqlx::Error> {
        let last_30 = matches!(window, PerformanceWindow::Last30Days);
        sqlx::query_as!(
            ContentPerformance,
            r#"
            SELECT m.content_id AS "content_id: ContentId",
                   c.title,
                   (CASE WHEN $1 THEN m.views_last_30_days ELSE m.views_last_7_days END)::bigint
                       AS "views!",
                   m.trend_direction,
                   m.avg_time_on_page_seconds
            FROM content_performance_metrics m
            JOIN markdown_content c ON c.id = m.content_id
            WHERE (CASE WHEN $1 THEN m.views_last_30_days ELSE m.views_last_7_days END) > 0
            ORDER BY 3 DESC, c.title
            LIMIT $2
            "#,
            last_30,
            limit
        )
        .fetch_all(&*self.pool)
        .await
    }
}
