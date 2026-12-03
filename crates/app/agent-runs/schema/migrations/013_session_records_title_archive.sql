-- What an owner sets on a session's record: the title they gave it, NULL
-- while it is named after its context or its agent, and when they archived
-- it, NULL while it is listed. New columns.
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS title TEXT;
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS archived_at TIMESTAMPTZ;
