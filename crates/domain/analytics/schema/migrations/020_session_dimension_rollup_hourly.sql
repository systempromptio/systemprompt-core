-- Human visits per hour and dimension (schema/session_dimension_rollup_hourly.sql).
-- The table is the base schema's text; every hour that already holds a human
-- session is queued, keys only, for `refresh_session_dimension_rollup_hourly`,
-- which the `backfill_rollups` job drains. Sessions written after this
-- migration are counted by the statement triggers, and a queued hour is
-- rebuilt whole from the ledger.
CREATE TABLE IF NOT EXISTS session_dimension_rollup_hourly (
    bucket TIMESTAMPTZ NOT NULL,
    dimension TEXT NOT NULL CHECK (dimension IN ('all', 'source', 'country', 'device')),
    dimension_key TEXT NOT NULL,
    sessions BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket, dimension, dimension_key)
);

INSERT INTO projection_backlog (projection, key)
SELECT DISTINCT 'session_dimension_rollup_hourly',
       to_char(date_trunc('hour', started_at, 'UTC') AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24":00:00Z"')
FROM user_sessions
WHERE is_human_traffic(is_bot, is_ai_crawler, is_scanner, is_behavioral_bot)
ON CONFLICT DO NOTHING;
