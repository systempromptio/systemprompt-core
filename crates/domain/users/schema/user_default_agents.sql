-- A person's default agent: the agent a client addresses when the person names
-- none. The name is checked against the agents the person may use when it is
-- written and again when it is read, so a row naming an agent since removed or
-- withheld reads as no default. The foreign key removes the row with its user.
CREATE TABLE IF NOT EXISTS user_default_agents (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    agent_name TEXT NOT NULL CHECK (length(agent_name) BETWEEN 1 AND 64),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
