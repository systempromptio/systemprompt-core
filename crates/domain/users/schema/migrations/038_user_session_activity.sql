-- Each user's latest session activity (schema/user_session_activity.sql). The
-- table is the base schema's text; every user that already holds a session
-- is queued, keys only, for `refresh_user_session_activity`, which the
-- `user_session_activity_rollup` job drains. Sessions written after this
-- migration are stamped or queued by the statement triggers.
CREATE TABLE IF NOT EXISTS user_session_activity (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    last_activity_at TIMESTAMPTZ NOT NULL
);

INSERT INTO projection_backlog (projection, key)
SELECT DISTINCT 'user_session_activity', user_id
FROM user_sessions
WHERE user_id IS NOT NULL
ON CONFLICT DO NOTHING;
