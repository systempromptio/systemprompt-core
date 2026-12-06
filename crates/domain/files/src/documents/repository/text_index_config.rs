//! Rebuilding search index rows built with another text-search configuration.
//!
//! Each batch rebuilds the vector of the rows whose recorded
//! configuration differs from the given one, from their stored plain text,
//! and records the given one. Rows a concurrent batch holds are skipped.
//! [`DocumentTextIndexRepository::text_config_exists`] asks the database
//! whether a configuration name is installed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::DocumentTextIndexRepository;
use super::rows::RepoResult;

impl DocumentTextIndexRepository {
    pub async fn text_config_exists(&self, text_config: &str) -> RepoResult<bool> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_catalog.pg_ts_config c
                   JOIN pg_catalog.pg_namespace n ON n.oid = c.cfgnamespace
                   WHERE c.cfgname = split_part($1, '.', -1)
                     AND CASE WHEN strpos($1, '.') > 0 THEN n.nspname = split_part($1, '.', 1)
                              ELSE pg_catalog.pg_ts_config_is_visible(c.oid) END) AS "exists!""#,
            text_config,
        )
        .fetch_one(&*self.pools.write)
        .await?)
    }

    pub async fn reconfigure_batch(&self, text_config: &str, limit: i64) -> RepoResult<u64> {
        let done = sqlx::query!(
            "UPDATE document_text_index t
                SET body = to_tsvector($1::text::regconfig, t.plain_text),
                    text_config = $1::text,
                    updated_at = now()
              WHERE t.document_id IN (
                  SELECT s.document_id FROM document_text_index s
                  WHERE s.text_config <> $1::text
                  ORDER BY s.document_id
                  LIMIT $2
                  FOR UPDATE SKIP LOCKED)",
            text_config,
            limit.max(1),
        )
        .execute(&*self.pools.write)
        .await?;
        Ok(done.rows_affected())
    }
}
