-- Deterministic lock order in the context and gateway-session rollup
-- triggers (schema/ai_context_rollup_hourly.sql,
-- schema/ai_gateway_session_rollup_hourly.sql); the functions are the base
-- schema's text. An update of `ai_requests` locks the gateway-session rollup
-- rows of every session-hour it touches, in primary-key order, whether or not
-- a rolled-up column changed, so a transaction's first update takes them
-- between the context and usage rollup rows the triggers before and after it
-- lock; an update whose context columns changed locks the conversation-hour's
-- context rollup rows in primary-key order before it writes them. Replacing a
-- trigger function changes only its catalog row: no table is rewritten or
-- scanned, the triggers that call it are untouched, and no row is written, so
-- the file declares no cost.
CREATE OR REPLACE FUNCTION ai_context_rollup_apply()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    changed CONSTANT TEXT := '(n.created_at, n.user_id, n.context_id, n.model, n.task_id, '
        'n.traffic, n.status, n.tokens_used, n.cost_microdollars) IS DISTINCT FROM '
        '(o.created_at, o.user_id, o.context_id, o.model, o.task_id, o.traffic, o.status, '
        'o.tokens_used, o.cost_microdollars)';
    departed TEXT := 'SELECT o.created_at, o.context_id FROM old_rows o';
BEGIN
    IF TG_OP = 'INSERT' THEN
        EXECUTE ai_context_rollup_upsert_sql('SELECT n.*, 1 AS sign FROM new_rows n');
        RETURN NULL;
    ELSIF TG_OP = 'UPDATE' THEN
        EXECUTE 'SELECT 1 FROM ai_context_rollup_hourly r WHERE (r.bucket, r.context_id) IN ('
            || 'SELECT date_trunc(''hour'', o.created_at, ''UTC''), o.context_id '
            || 'FROM old_rows o JOIN new_rows n ON n.id = o.id WHERE ' || changed
            || ' UNION SELECT date_trunc(''hour'', n.created_at, ''UTC''), n.context_id '
            || 'FROM new_rows n JOIN old_rows o ON o.id = n.id WHERE ' || changed
            || ') ORDER BY r.bucket, r.user_id, r.context_id, r.model, r.agent_name, r.traffic, '
            || 'r.status FOR UPDATE';
        EXECUTE ai_context_rollup_upsert_sql(
            'SELECT n.*, 1 AS sign FROM new_rows n JOIN old_rows o ON o.id = n.id WHERE ' || changed
            || ' UNION ALL SELECT o.*, -1 AS sign FROM old_rows o JOIN new_rows n ON n.id = o.id WHERE '
            || changed);
        departed := departed || ' JOIN new_rows n ON n.id = o.id WHERE ' || changed;
    ELSE
        EXECUTE ai_context_rollup_upsert_sql('SELECT o.*, -1 AS sign FROM old_rows o');
    END IF;
    DELETE FROM ai_context_rollup_hourly
    WHERE request_count = 0
      AND bucket = ANY(ARRAY(SELECT DISTINCT date_trunc('hour', o.created_at, 'UTC') FROM old_rows o));
    EXECUTE format('
    UPDATE ai_context_rollup_hourly r
    SET last_activity = (
        SELECT MAX(a.created_at)
        FROM ai_requests a
        LEFT JOIN ai_task_agents t ON t.task_id = a.task_id
        WHERE a.context_id = r.context_id
          AND a.created_at >= r.bucket AND a.created_at < r.bucket + interval ''1 hour''
          AND a.user_id = r.user_id AND COALESCE(a.model, '''') = r.model
          AND COALESCE(t.agent_name, '''') = r.agent_name
          AND a.traffic = r.traffic AND a.status = r.status)
    WHERE (r.bucket, r.context_id) IN (
        SELECT DISTINCT date_trunc(''hour'', d.created_at, ''UTC''), d.context_id FROM (%s) d)',
        departed);
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION ai_gateway_session_rollup_apply()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    changed CONSTANT TEXT := '(n.created_at, n.session_id, n.user_id, n.task_id, n.message_count) '
        'IS DISTINCT FROM (o.created_at, o.session_id, o.user_id, o.task_id, o.message_count)';
    departed TEXT := 'SELECT o.created_at, o.session_id FROM old_rows o';
BEGIN
    IF TG_OP = 'INSERT' THEN
        EXECUTE ai_gateway_session_rollup_upsert_sql('SELECT n.*, 1 AS sign FROM new_rows n');
        RETURN NULL;
    ELSIF TG_OP = 'UPDATE' THEN
        PERFORM 1 FROM ai_gateway_session_rollup_hourly r
        WHERE (r.bucket, r.session_id) IN (
            SELECT date_trunc('hour', n.created_at, 'UTC'), n.session_id FROM new_rows n
            WHERE n.session_id IS NOT NULL
            UNION
            SELECT date_trunc('hour', o.created_at, 'UTC'), o.session_id FROM old_rows o
            WHERE o.session_id IS NOT NULL)
        ORDER BY r.bucket, r.session_id, r.user_id
        FOR UPDATE;
        EXECUTE ai_gateway_session_rollup_upsert_sql(
            'SELECT n.*, 1 AS sign FROM new_rows n JOIN old_rows o ON o.id = n.id WHERE ' || changed
            || ' UNION ALL SELECT o.*, -1 AS sign FROM old_rows o JOIN new_rows n ON n.id = o.id WHERE '
            || changed);
        departed := departed || ' JOIN new_rows n ON n.id = o.id WHERE ' || changed;
    ELSE
        EXECUTE ai_gateway_session_rollup_upsert_sql('SELECT o.*, -1 AS sign FROM old_rows o');
    END IF;
    DELETE FROM ai_gateway_session_rollup_hourly
    WHERE request_count = 0
      AND bucket = ANY(ARRAY(SELECT DISTINCT date_trunc('hour', o.created_at, 'UTC') FROM old_rows o));
    EXECUTE format('
    UPDATE ai_gateway_session_rollup_hourly r
    SET (first_at, last_at) = (
        SELECT MIN(a.created_at), MAX(a.created_at)
        FROM ai_requests a
        WHERE a.session_id = r.session_id AND a.user_id = r.user_id AND a.task_id IS NULL
          AND a.created_at >= r.bucket AND a.created_at < r.bucket + interval ''1 hour'')
    WHERE (r.bucket, r.session_id) IN (
        SELECT DISTINCT date_trunc(''hour'', d.created_at, ''UTC''), d.session_id FROM (%s) d
        WHERE d.session_id IS NOT NULL)',
        departed);
    RETURN NULL;
END $$;
