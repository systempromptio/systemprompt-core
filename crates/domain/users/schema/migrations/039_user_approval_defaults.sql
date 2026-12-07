-- Each person's approval default (schema/user_approval_defaults.sql). The
-- table is the base schema's text: a new, empty table whose one foreign key
-- points at users, which is not a large table.
CREATE TABLE IF NOT EXISTS user_approval_defaults (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    approval_default TEXT NOT NULL CHECK (approval_default IN ('follow_rules', 'ask_every_time')),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
