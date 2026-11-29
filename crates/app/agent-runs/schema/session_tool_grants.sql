-- "Always allow this tool for this session": one row per (session, tool),
-- written when an approval is decided as allowed_for_session. It applies to
-- that session alone, goes with it, and names who granted it and when. The
-- first grant wins: a second is ON CONFLICT DO NOTHING on the primary key.
-- expires_at is set when the session ends; a grant past it is not consulted.
--
CREATE TABLE IF NOT EXISTS session_tool_grants (
    context_id TEXT NOT NULL REFERENCES session_records(context_id) ON DELETE CASCADE,
    tool TEXT NOT NULL,
    granted_by TEXT NOT NULL,
    granted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ,
    PRIMARY KEY (context_id, tool)
);
