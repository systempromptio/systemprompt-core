-- Human visits per hour and dimension, and each user's latest session
-- activity, both kept at write time. Migration 039 fills them from the rows an
-- upgraded database already holds.
--
-- Why: this file only creates objects. CREATE TRIGGER takes SHARE ROW
-- EXCLUSIVE on user_sessions and users, and the runner holds every lock until
-- the file's transaction commits, so a recount here would stop every session
-- write on every node for as long as the recount ran.
ALTER TABLE users ADD COLUMN IF NOT EXISTS last_session_activity_at TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS session_dimension_rollup_hourly (
    bucket TIMESTAMPTZ NOT NULL,
    dimension TEXT NOT NULL CHECK (dimension IN ('all', 'source', 'country', 'device')),
    dimension_key TEXT NOT NULL,
    sessions BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket, dimension, dimension_key)
);

COMMENT ON TABLE session_dimension_rollup_hourly IS 'Human sessions that made at least one request, per hour and per referrer source, country and device (dimension all counts each once), for sessions whose user is not deleted; maintained by statement triggers on user_sessions and users';

CREATE OR REPLACE FUNCTION session_is_counted_visit(
    is_bot BOOLEAN,
    is_ai_crawler BOOLEAN,
    is_scanner BOOLEAN,
    is_behavioral_bot BOOLEAN,
    request_count INTEGER
) RETURNS BOOLEAN
LANGUAGE sql IMMUTABLE PARALLEL SAFE
AS $$
    SELECT is_human_traffic(is_bot, is_ai_crawler, is_scanner, is_behavioral_bot)
        AND request_count > 0
$$;

CREATE OR REPLACE FUNCTION session_dimension_keys(
    referrer_source TEXT,
    country TEXT,
    device_type TEXT
) RETURNS TABLE (dimension TEXT, dimension_key TEXT)
LANGUAGE sql IMMUTABLE PARALLEL SAFE
AS $$
    VALUES ('all', ''),
           ('source', COALESCE(referrer_source, '')),
           ('country', COALESCE(NULLIF(country, ''), 'Unknown')),
           ('device', COALESCE(NULLIF(device_type, ''), 'Unknown'))
$$;

CREATE OR REPLACE FUNCTION session_dimension_rollup_rebuild()
RETURNS BIGINT LANGUAGE plpgsql AS $$
DECLARE written BIGINT;
BEGIN
    LOCK TABLE session_dimension_rollup_hourly IN SHARE ROW EXCLUSIVE MODE;
    DELETE FROM session_dimension_rollup_hourly;
    INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
    SELECT date_trunc('hour', s.started_at), k.dimension, k.dimension_key, COUNT(*)
    FROM user_sessions s
    CROSS JOIN LATERAL session_dimension_keys(s.referrer_source, s.country, s.device_type) k
    WHERE session_is_counted_visit(s.is_bot, s.is_ai_crawler, s.is_scanner, s.is_behavioral_bot, s.request_count)
      AND NOT EXISTS (SELECT 1 FROM users d WHERE d.id = s.user_id AND d.status = 'deleted')
    GROUP BY 1, 2, 3;
    GET DIAGNOSTICS written = ROW_COUNT;
    RETURN written;
END $$;

CREATE OR REPLACE FUNCTION session_dimension_rollup_inserted()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
    SELECT date_trunc('hour', n.started_at), k.dimension, k.dimension_key, COUNT(*)
    FROM new_rows n
    CROSS JOIN LATERAL session_dimension_keys(n.referrer_source, n.country, n.device_type) k
    WHERE session_is_counted_visit(n.is_bot, n.is_ai_crawler, n.is_scanner, n.is_behavioral_bot, n.request_count)
      AND NOT EXISTS (SELECT 1 FROM users d WHERE d.id = n.user_id AND d.status = 'deleted')
    GROUP BY 1, 2, 3
    ORDER BY 1, 2, 3
    ON CONFLICT (bucket, dimension, dimension_key) DO UPDATE
        SET sessions = session_dimension_rollup_hourly.sessions + EXCLUDED.sessions;
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION session_dimension_rollup_deleted()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
    SELECT date_trunc('hour', o.started_at), k.dimension, k.dimension_key, -COUNT(*)
    FROM old_rows o
    CROSS JOIN LATERAL session_dimension_keys(o.referrer_source, o.country, o.device_type) k
    WHERE session_is_counted_visit(o.is_bot, o.is_ai_crawler, o.is_scanner, o.is_behavioral_bot, o.request_count)
      AND NOT EXISTS (SELECT 1 FROM users d WHERE d.id = o.user_id AND d.status = 'deleted')
    GROUP BY 1, 2, 3
    ORDER BY 1, 2, 3
    ON CONFLICT (bucket, dimension, dimension_key) DO UPDATE
        SET sessions = session_dimension_rollup_hourly.sessions + EXCLUDED.sessions;
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION session_dimension_rollup_updated()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    WITH moved AS (
        SELECT date_trunc('hour', o.started_at) AS old_bucket, date_trunc('hour', n.started_at) AS new_bucket,
               o.user_id AS old_user_id, n.user_id AS new_user_id,
               session_is_counted_visit(o.is_bot, o.is_ai_crawler, o.is_scanner, o.is_behavioral_bot, o.request_count) AS old_counted,
               session_is_counted_visit(n.is_bot, n.is_ai_crawler, n.is_scanner, n.is_behavioral_bot, n.request_count) AS new_counted,
               o.referrer_source AS old_source, n.referrer_source AS new_source,
               o.country AS old_country, n.country AS new_country,
               o.device_type AS old_device, n.device_type AS new_device
        FROM new_rows n
        JOIN old_rows o ON o.session_id = n.session_id
    ),
    changed AS (
        SELECT * FROM moved
        WHERE (old_bucket, old_counted, old_user_id, old_source, old_country, old_device)
              IS DISTINCT FROM (new_bucket, new_counted, new_user_id, new_source, new_country, new_device)
          AND (old_counted OR new_counted)
    ),
    deltas AS (
        SELECT c.old_bucket AS bucket, k.dimension, k.dimension_key, -1::BIGINT AS delta
        FROM changed c
        CROSS JOIN LATERAL session_dimension_keys(c.old_source, c.old_country, c.old_device) k
        WHERE c.old_counted
          AND NOT EXISTS (SELECT 1 FROM users d WHERE d.id = c.old_user_id AND d.status = 'deleted')
        UNION ALL
        SELECT c.new_bucket, k.dimension, k.dimension_key, 1::BIGINT
        FROM changed c
        CROSS JOIN LATERAL session_dimension_keys(c.new_source, c.new_country, c.new_device) k
        WHERE c.new_counted
          AND NOT EXISTS (SELECT 1 FROM users d WHERE d.id = c.new_user_id AND d.status = 'deleted')
    )
    INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
    SELECT bucket, dimension, dimension_key, SUM(delta)
    FROM deltas
    GROUP BY 1, 2, 3
    HAVING SUM(delta) <> 0
    ORDER BY 1, 2, 3
    ON CONFLICT (bucket, dimension, dimension_key) DO UPDATE
        SET sessions = session_dimension_rollup_hourly.sessions + EXCLUDED.sessions;
    RETURN NULL;
END $$;

-- Why: a column list cannot be combined with transition tables, so the
-- trigger fires on every UPDATE of users and leaves before touching
-- user_sessions unless a row crossed status 'deleted'.
CREATE OR REPLACE FUNCTION session_dimension_rollup_user_status_changed()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM new_rows n JOIN old_rows o ON o.id = n.id
        WHERE (o.status = 'deleted') IS DISTINCT FROM (n.status = 'deleted')
    ) THEN
        RETURN NULL;
    END IF;
    INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
    SELECT date_trunc('hour', s.started_at), k.dimension, k.dimension_key,
           SUM(CASE WHEN n.status = 'deleted' THEN -1 ELSE 1 END)
    FROM new_rows n
    JOIN old_rows o ON o.id = n.id
    JOIN user_sessions s ON s.user_id = n.id
    CROSS JOIN LATERAL session_dimension_keys(s.referrer_source, s.country, s.device_type) k
    WHERE (o.status = 'deleted') IS DISTINCT FROM (n.status = 'deleted')
      AND session_is_counted_visit(s.is_bot, s.is_ai_crawler, s.is_scanner, s.is_behavioral_bot, s.request_count)
    GROUP BY 1, 2, 3
    ORDER BY 1, 2, 3
    ON CONFLICT (bucket, dimension, dimension_key) DO UPDATE
        SET sessions = session_dimension_rollup_hourly.sessions + EXCLUDED.sessions;
    RETURN NULL;
END $$;

-- A hard delete of a user already in status 'deleted' cascades to sessions
-- the counts no longer hold; the cascade's delete trigger will subtract them
-- once more (the user row is gone by then), so they are added back first.
CREATE OR REPLACE FUNCTION session_dimension_rollup_deleted_user_removed()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.status = 'deleted' THEN
        INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
        SELECT date_trunc('hour', s.started_at), k.dimension, k.dimension_key, COUNT(*)
        FROM user_sessions s
        CROSS JOIN LATERAL session_dimension_keys(s.referrer_source, s.country, s.device_type) k
        WHERE s.user_id = OLD.id
          AND session_is_counted_visit(s.is_bot, s.is_ai_crawler, s.is_scanner, s.is_behavioral_bot, s.request_count)
        GROUP BY 1, 2, 3
        ORDER BY 1, 2, 3
        ON CONFLICT (bucket, dimension, dimension_key) DO UPDATE
            SET sessions = session_dimension_rollup_hourly.sessions + EXCLUDED.sessions;
    END IF;
    RETURN OLD;
END $$;

DROP TRIGGER IF EXISTS session_dimension_rollup_insert ON user_sessions;
CREATE TRIGGER session_dimension_rollup_insert
    AFTER INSERT ON user_sessions
    REFERENCING NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION session_dimension_rollup_inserted();

DROP TRIGGER IF EXISTS session_dimension_rollup_delete ON user_sessions;
CREATE TRIGGER session_dimension_rollup_delete
    AFTER DELETE ON user_sessions
    REFERENCING OLD TABLE AS old_rows
    FOR EACH STATEMENT EXECUTE FUNCTION session_dimension_rollup_deleted();

DROP TRIGGER IF EXISTS session_dimension_rollup_update ON user_sessions;
CREATE TRIGGER session_dimension_rollup_update
    AFTER UPDATE ON user_sessions
    REFERENCING OLD TABLE AS old_rows NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION session_dimension_rollup_updated();

DROP TRIGGER IF EXISTS session_dimension_rollup_user_status ON users;
CREATE TRIGGER session_dimension_rollup_user_status
    AFTER UPDATE ON users
    REFERENCING OLD TABLE AS old_rows NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION session_dimension_rollup_user_status_changed();

DROP TRIGGER IF EXISTS session_dimension_rollup_user_delete ON users;
CREATE TRIGGER session_dimension_rollup_user_delete
    BEFORE DELETE ON users
    FOR EACH ROW EXECUTE FUNCTION session_dimension_rollup_deleted_user_removed();

CREATE OR REPLACE FUNCTION user_session_activity_rebuild()
RETURNS BIGINT LANGUAGE plpgsql AS $$
DECLARE written BIGINT;
BEGIN
    UPDATE users u
    SET last_session_activity_at = l.last_activity_at
    FROM (
        SELECT user_id, MAX(last_activity_at) AS last_activity_at
        FROM user_sessions
        WHERE user_id IS NOT NULL AND last_activity_at IS NOT NULL
        GROUP BY user_id
    ) l
    WHERE u.id = l.user_id
      AND (u.last_session_activity_at IS NULL OR u.last_session_activity_at < l.last_activity_at);
    GET DIAGNOSTICS written = ROW_COUNT;
    RETURN written;
END $$;

CREATE OR REPLACE FUNCTION user_session_activity_stamped()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE users u
    SET last_session_activity_at = l.last_activity_at
    FROM (
        SELECT user_id, MAX(last_activity_at) AS last_activity_at
        FROM new_rows
        WHERE user_id IS NOT NULL AND last_activity_at IS NOT NULL
        GROUP BY user_id
    ) l
    WHERE u.id = l.user_id
      AND (u.last_session_activity_at IS NULL OR u.last_session_activity_at < l.last_activity_at);
    RETURN NULL;
END $$;

DROP TRIGGER IF EXISTS user_session_activity_insert ON user_sessions;
CREATE TRIGGER user_session_activity_insert
    AFTER INSERT ON user_sessions
    REFERENCING NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION user_session_activity_stamped();

DROP TRIGGER IF EXISTS user_session_activity_update ON user_sessions;
CREATE TRIGGER user_session_activity_update
    AFTER UPDATE ON user_sessions
    REFERENCING NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION user_session_activity_stamped();
