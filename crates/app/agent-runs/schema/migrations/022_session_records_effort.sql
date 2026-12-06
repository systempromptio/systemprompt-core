-- A Remote session keeps the reasoning effort level its start chose, so a
-- re-launch of a released session takes it again; NULL keeps the session's
-- own, which is how every session started before the column existed runs.
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS effort TEXT;
