-- A session's "always allow" grant ends with the session: expires_at is set
-- when the session reaches a terminal state, and a grant past it is no
-- longer consulted. NULL while the session runs. New nullable column, no
-- rewrite.
ALTER TABLE session_tool_grants ADD COLUMN IF NOT EXISTS expires_at TIMESTAMPTZ;
