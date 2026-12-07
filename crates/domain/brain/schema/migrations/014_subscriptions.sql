-- Runtime subscriptions: a user, agent, role or project subscribes to a
-- declared topic (the facts under it rank higher in that subject's recalls)
-- or mutes it (its facts are withheld as `muted`). A row only reorders or
-- removes what visibility already allows; it never widens access. Rows are
-- keyed by subject and topic, so a change is one upsert and "default" is a
-- delete. The topic is not a foreign key: topics are declarations that come
-- and go with the config plane, and a row for an undeclared topic is inert.
-- `set_by` names the caller who wrote the row. A new empty table, so the
-- file is idempotent and replays.
-- @cost: rows=0 measured=0.1s triggers=live

CREATE TABLE IF NOT EXISTS brain_subscriptions (
    subject_kind TEXT NOT NULL CHECK (subject_kind IN ('user', 'agent', 'role', 'project')),
    subject_id TEXT NOT NULL CHECK (length(subject_id) BETWEEN 1 AND 255),
    topic_id TEXT NOT NULL CHECK (topic_id ~ '^[a-z0-9_.-]{1,64}$'),
    state TEXT NOT NULL CHECK (state IN ('subscribed', 'muted')),
    set_by TEXT NOT NULL,
    set_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (subject_kind, subject_id, topic_id)
);

CREATE INDEX IF NOT EXISTS idx_brain_subscriptions_topic
    ON brain_subscriptions (topic_id);
