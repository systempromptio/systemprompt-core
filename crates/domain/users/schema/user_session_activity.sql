-- The latest session activity of each user, stamped at write time on
-- `users.last_session_activity_at` (store, don't compute).
--
-- A statement trigger on user_sessions advances the stamp when an inserted or
-- updated session carries a later `last_activity_at` for its owner; it never
-- moves the stamp back, so a purged or reassigned session leaves the latest
-- activity the user has recorded. NULL means the user has recorded none.
-- `user_session_activity_rebuild()` recomputes the stamp from the ledger and
-- is what migration 039 runs on an upgraded database.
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
