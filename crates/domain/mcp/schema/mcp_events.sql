CREATE TABLE IF NOT EXISTS mcp_events (
    seq BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id TEXT NOT NULL UNIQUE,
    server_name TEXT NOT NULL,
    name TEXT NOT NULL,
    audience_user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
    data JSONB NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    event_key TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mcp_events_stream
    ON mcp_events (server_name, name, seq);
CREATE UNIQUE INDEX IF NOT EXISTS idx_mcp_events_key
    ON mcp_events (server_name, name, event_key);
CREATE INDEX IF NOT EXISTS idx_mcp_events_occurred_at
    ON mcp_events (occurred_at);
CREATE INDEX IF NOT EXISTS idx_mcp_events_audience
    ON mcp_events (audience_user_id) WHERE audience_user_id IS NOT NULL;
