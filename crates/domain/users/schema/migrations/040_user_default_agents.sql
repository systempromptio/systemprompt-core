-- Each person's default agent (schema/user_default_agents.sql). The table is
-- the base schema's text: a new, empty table whose one foreign key points at
-- users, which is not a large table.
CREATE TABLE IF NOT EXISTS user_default_agents (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    agent_name TEXT NOT NULL CHECK (length(agent_name) BETWEEN 1 AND 64),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
