-- A person's approval default: whether a tool call the rules allow runs
-- (follow_rules) or is held for the person (ask_every_time). The value only
-- tightens the rules; no value loosens one. A user with no row follows the
-- rules. The foreign key removes the row with its user.
CREATE TABLE IF NOT EXISTS user_approval_defaults (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    approval_default TEXT NOT NULL CHECK (approval_default IN ('follow_rules', 'ask_every_time')),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
