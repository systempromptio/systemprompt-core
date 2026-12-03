-- The latest session activity of each user, kept at write time (store, don't
-- compute).
--
--   user_session_activity  one row per user that holds a session: the latest
--                          `last_activity_at` among its sessions, to within
--                          one minute
--
-- A projection keyed by user id. Statement triggers on user_sessions stamp it
-- where the transition table alone determines the value: an insert or update
-- advances a user's row only when the session's activity is more than a minute
-- past the stored value, so the per-request activity bump on a session writes
-- this table at most once a minute per user and never writes `users`. A
-- delete, or an update that moves a session to another user, can only be
-- answered from the sessions left, so it queues each user whose stored
-- activity may have left with the row (`queue_projection_backlog`); until the
-- drain such a row is pending. The foreign key removes the row with its user.
-- `refresh_user_session_activity(keys)` recounts the users named by `keys`
-- and removes the row of a user left with no session; migration 038 queues
-- every user that holds a session and the `user_session_activity_rollup` job
-- drains them.
CREATE TABLE IF NOT EXISTS user_session_activity (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    last_activity_at TIMESTAMPTZ NOT NULL
);

COMMENT ON TABLE user_session_activity IS 'The latest last_activity_at among each user''s sessions, to within one minute; maintained by statement triggers on user_sessions';

CREATE OR REPLACE FUNCTION refresh_user_session_activity(keys TEXT[])
RETURNS BIGINT LANGUAGE plpgsql AS $$
DECLARE
    written BIGINT;
    removed BIGINT;
BEGIN
    PERFORM 1 FROM user_session_activity WHERE user_id = ANY(keys) ORDER BY user_id FOR UPDATE;
    INSERT INTO user_session_activity (user_id, last_activity_at)
    SELECT s.user_id, MAX(s.last_activity_at)
    FROM user_sessions s
    WHERE s.user_id = ANY(keys)
    GROUP BY s.user_id
    ORDER BY s.user_id
    ON CONFLICT (user_id) DO UPDATE SET last_activity_at = EXCLUDED.last_activity_at
        WHERE user_session_activity.last_activity_at <> EXCLUDED.last_activity_at;
    GET DIAGNOSTICS written = ROW_COUNT;
    DELETE FROM user_session_activity a
    WHERE a.user_id = ANY(keys)
      AND NOT EXISTS (SELECT 1 FROM user_sessions s WHERE s.user_id = a.user_id);
    GET DIAGNOSTICS removed = ROW_COUNT;
    RETURN written + removed;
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
        PERFORM queue_projection_backlog('user_session_activity', left_users);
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
        PERFORM queue_projection_backlog('user_session_activity', left_users);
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
