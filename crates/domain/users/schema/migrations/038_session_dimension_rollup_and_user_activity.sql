-- Human visits per hour and dimension, and each user's latest session
-- activity, both kept at write time. Migration 039 fills them from the rows an
-- upgraded database already holds.
--
-- Why: this file only creates objects. CREATE TRIGGER takes SHARE ROW
-- EXCLUSIVE on user_sessions and users, and the runner holds every lock until
-- the file's transaction commits, so a recount here would stop every session
-- write on every node for as long as the recount ran.

-- Human visits per hour and dimension, counted at write time (store, don't
-- compute).
--
--   session_dimension_rollup_hourly  sessions per hour bucket that pass
--                                    `is_human_traffic` and made at least one
--                                    request, once under dimension 'all' and
--                                    once under each of 'source', 'country'
--                                    and 'device', excluding the sessions of
--                                    users whose status is 'deleted', exactly
--                                    as report_clean_traffic does
--
-- `session_is_counted_visit` is the membership rule and
-- `session_dimension_keys` the one place a session's keys are derived.
-- Statement triggers on user_sessions move a count when a session is
-- inserted, deleted, enters or leaves membership, or changes bucket, owner or
-- key; a statement trigger on users moves a user's sessions out of (or back
-- into) the counts when its status crosses 'deleted'.
-- `session_dimension_rollup_recount(from, to)` recomputes the buckets of the
-- hours in [from, to) from the ledger, holding the counter's SHARE ROW
-- EXCLUSIVE lock only for that range; migration 039 walks it a day at a time
-- on an upgraded database.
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

CREATE OR REPLACE FUNCTION session_dimension_rollup_recount(from_hour TIMESTAMPTZ, to_hour TIMESTAMPTZ)
RETURNS BIGINT LANGUAGE plpgsql AS $$
DECLARE
    lo TIMESTAMPTZ := date_trunc('hour', from_hour);
    hi TIMESTAMPTZ := date_trunc('hour', to_hour);
    written BIGINT;
BEGIN
    LOCK TABLE session_dimension_rollup_hourly IN SHARE ROW EXCLUSIVE MODE;
    DELETE FROM session_dimension_rollup_hourly WHERE bucket >= lo AND bucket < hi;
    INSERT INTO session_dimension_rollup_hourly (bucket, dimension, dimension_key, sessions)
    SELECT date_trunc('hour', s.started_at), k.dimension, k.dimension_key, COUNT(*)
    FROM user_sessions s
    CROSS JOIN LATERAL session_dimension_keys(s.referrer_source, s.country, s.device_type) k
    WHERE s.started_at >= lo AND s.started_at < hi
      AND session_is_counted_visit(s.is_bot, s.is_ai_crawler, s.is_scanner, s.is_behavioral_bot, s.request_count)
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
-- The latest session activity of each user, kept at write time (store, don't
-- compute).
--
--   user_session_activity  one row per user that holds a session: the latest
--                          `last_activity_at` among its sessions, to within
--                          one minute
--
-- Statement triggers on user_sessions keep it. An insert or update advances a
-- user's row only when the session's activity is more than a minute past the
-- stored value, so the per-request activity bump on a session writes this
-- table at most once a minute per user and never writes `users`. A delete,
-- or an update that moves a session to another user, recounts each user whose
-- stored activity may have left with the row and removes the row of a user
-- left with no session. The foreign key removes the row with its user.
-- `user_session_activity_recount(after, batch)` recounts the next `batch`
-- users after the id `after` and returns the last id it took (NULL past the
-- end); migration 039 walks it on an upgraded database.
CREATE TABLE IF NOT EXISTS user_session_activity (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    last_activity_at TIMESTAMPTZ NOT NULL
);

COMMENT ON TABLE user_session_activity IS 'The latest last_activity_at among each user''s sessions, to within one minute; maintained by statement triggers on user_sessions';

CREATE OR REPLACE FUNCTION user_session_activity_forget(user_ids TEXT[])
RETURNS VOID LANGUAGE plpgsql AS $$
BEGIN
    UPDATE user_session_activity a
    SET last_activity_at = l.last_activity_at
    FROM (
        SELECT s.user_id, MAX(s.last_activity_at) AS last_activity_at
        FROM user_sessions s
        WHERE s.user_id = ANY(user_ids)
        GROUP BY s.user_id
    ) l
    WHERE a.user_id = l.user_id AND a.last_activity_at <> l.last_activity_at;
    DELETE FROM user_session_activity a
    WHERE a.user_id = ANY(user_ids)
      AND NOT EXISTS (SELECT 1 FROM user_sessions s WHERE s.user_id = a.user_id);
END $$;

CREATE OR REPLACE FUNCTION user_session_activity_recount(after_user_id TEXT, batch_size INTEGER)
RETURNS TEXT LANGUAGE plpgsql AS $$
DECLARE
    batch TEXT[];
BEGIN
    SELECT array_agg(id ORDER BY id) INTO batch
    FROM (SELECT id FROM users WHERE id > after_user_id ORDER BY id LIMIT batch_size) ids;
    IF batch IS NULL THEN
        RETURN NULL;
    END IF;
    INSERT INTO user_session_activity (user_id, last_activity_at)
    SELECT s.user_id, MAX(s.last_activity_at)
    FROM user_sessions s
    WHERE s.user_id = ANY(batch)
    GROUP BY s.user_id
    ORDER BY s.user_id
    ON CONFLICT (user_id) DO UPDATE SET last_activity_at = EXCLUDED.last_activity_at
        WHERE user_session_activity.last_activity_at <> EXCLUDED.last_activity_at;
    DELETE FROM user_session_activity a
    WHERE a.user_id = ANY(batch)
      AND NOT EXISTS (SELECT 1 FROM user_sessions s WHERE s.user_id = a.user_id);
    RETURN batch[array_length(batch, 1)];
END $$;

CREATE OR REPLACE FUNCTION user_session_activity_inserted()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE user_session_activity a
    SET last_activity_at = l.last_activity_at
    FROM (
        SELECT user_id, MAX(last_activity_at) AS last_activity_at
        FROM new_rows
        WHERE user_id IS NOT NULL
        GROUP BY user_id
    ) l
    WHERE a.user_id = l.user_id
      AND a.last_activity_at < l.last_activity_at - INTERVAL '1 minute';
    INSERT INTO user_session_activity (user_id, last_activity_at)
    SELECT l.user_id, l.last_activity_at
    FROM (
        SELECT user_id, MAX(last_activity_at) AS last_activity_at
        FROM new_rows
        WHERE user_id IS NOT NULL
        GROUP BY user_id
    ) l
    WHERE NOT EXISTS (SELECT 1 FROM user_session_activity a WHERE a.user_id = l.user_id)
    ORDER BY l.user_id
    ON CONFLICT (user_id) DO NOTHING;
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION user_session_activity_updated()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    left_users TEXT[];
BEGIN
    UPDATE user_session_activity a
    SET last_activity_at = l.last_activity_at
    FROM (
        SELECT user_id, MAX(last_activity_at) AS last_activity_at
        FROM new_rows
        WHERE user_id IS NOT NULL
        GROUP BY user_id
    ) l
    WHERE a.user_id = l.user_id
      AND a.last_activity_at < l.last_activity_at - INTERVAL '1 minute';
    INSERT INTO user_session_activity (user_id, last_activity_at)
    SELECT l.user_id, l.last_activity_at
    FROM (
        SELECT user_id, MAX(last_activity_at) AS last_activity_at
        FROM new_rows
        WHERE user_id IS NOT NULL
        GROUP BY user_id
    ) l
    WHERE NOT EXISTS (SELECT 1 FROM user_session_activity a WHERE a.user_id = l.user_id)
    ORDER BY l.user_id
    ON CONFLICT (user_id) DO NOTHING;
    SELECT array_agg(DISTINCT o.user_id) INTO left_users
    FROM old_rows o
    JOIN new_rows n ON n.session_id = o.session_id
    WHERE o.user_id IS NOT NULL AND o.user_id IS DISTINCT FROM n.user_id;
    IF left_users IS NOT NULL THEN
        PERFORM user_session_activity_forget(left_users);
    END IF;
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION user_session_activity_deleted()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    left_users TEXT[];
BEGIN
    SELECT array_agg(d.user_id) INTO left_users
    FROM (
        SELECT o.user_id
        FROM old_rows o
        JOIN user_session_activity a ON a.user_id = o.user_id
        GROUP BY o.user_id, a.last_activity_at
        HAVING MAX(o.last_activity_at) >= a.last_activity_at
    ) d;
    IF left_users IS NOT NULL THEN
        PERFORM user_session_activity_forget(left_users);
    END IF;
    RETURN NULL;
END $$;

DROP TRIGGER IF EXISTS user_session_activity_insert ON user_sessions;
CREATE TRIGGER user_session_activity_insert
    AFTER INSERT ON user_sessions
    REFERENCING NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION user_session_activity_inserted();

DROP TRIGGER IF EXISTS user_session_activity_update ON user_sessions;
CREATE TRIGGER user_session_activity_update
    AFTER UPDATE ON user_sessions
    REFERENCING OLD TABLE AS old_rows NEW TABLE AS new_rows
    FOR EACH STATEMENT EXECUTE FUNCTION user_session_activity_updated();

DROP TRIGGER IF EXISTS user_session_activity_delete ON user_sessions;
CREATE TRIGGER user_session_activity_delete
    AFTER DELETE ON user_sessions
    REFERENCING OLD TABLE AS old_rows
    FOR EACH STATEMENT EXECUTE FUNCTION user_session_activity_deleted();
