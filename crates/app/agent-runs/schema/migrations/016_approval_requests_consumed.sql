-- A held call a remote role's engine was allowed to run is spent by the one
-- tools/call that names it at the MCP proxy: consumed_at records when. The
-- spend is one UPDATE ... WHERE consumed_at IS NULL ... RETURNING, so two
-- concurrent sends cannot both spend it. Only an allowed call can be spent.
-- New nullable column, no rewrite; the CHECK is added NOT VALID and then
-- validated, and every existing row has consumed_at NULL. The constraint is
-- dropped first so the file also applies over a fresh install, whose base
-- schema already carries it.
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS consumed_at TIMESTAMPTZ;

ALTER TABLE approval_requests DROP CONSTRAINT IF EXISTS approval_consumed_when_allowed;

ALTER TABLE approval_requests
    ADD CONSTRAINT approval_consumed_when_allowed CHECK (
        consumed_at IS NULL OR status IN ('approved', 'allowed_for_session')
    ) NOT VALID;

ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_consumed_when_allowed;
