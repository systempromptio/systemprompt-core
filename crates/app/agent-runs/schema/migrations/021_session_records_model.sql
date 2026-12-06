-- A Remote session keeps the model its start chose, so a re-launch of a
-- released session runs on it again; NULL keeps the agent's own, which is
-- how every session started before the column existed runs.
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS model TEXT;
