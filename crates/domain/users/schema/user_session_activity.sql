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
