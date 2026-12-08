-- A sub-task's child session is kept as its own record, naming the session
-- whose sub-task started it; NULL is a session of its own, which is every
-- session recorded before the column existed. Deleting the parent deletes
-- its children.
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS parent_context_id TEXT
    REFERENCES session_records(context_id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS idx_session_records_parent
    ON session_records(parent_context_id) WHERE parent_context_id IS NOT NULL;
