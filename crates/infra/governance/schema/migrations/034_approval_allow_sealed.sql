-- An allow names the writer that recorded it and the window it admits in.
-- decision_marker is the literal 'approval_decider' on a decision the
-- instance's approval decider recorded ('migration_034' on an allow recorded
-- before this migration); decision_seal is that decider's keyed seal over the
-- call id, the status, the requester, the session, the managed MCP server and
-- tool, the held input's digest, the approver, the decision time and
-- allow_admits_until; allow_admits_until is the end of the window, counted
-- from the decision, in which the allow can be spent. An allowed row carries
-- all three, so a raw UPDATE that sets only the status fails here.
-- New nullable columns, no rewrite. Every allow recorded before this
-- migration is marked 'migration_034' with a window that has already ended
-- and a seal no key produced, so none of them can be spent; the table is not
-- large, so the backfill is one bounded UPDATE. Each CHECK is added NOT VALID
-- and then validated.
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS allow_admits_until TIMESTAMPTZ;
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS decision_marker TEXT;
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS decision_seal TEXT;

UPDATE approval_requests
SET decision_marker = 'migration_034',
    allow_admits_until = COALESCE(decided_at, NOW()),
    decision_seal = 'migration_034'
WHERE status IN ('approved', 'allowed_for_session')
  AND decision_marker IS NULL;

ALTER TABLE approval_requests DROP CONSTRAINT IF EXISTS approval_decision_marker_known;
ALTER TABLE approval_requests
    ADD CONSTRAINT approval_decision_marker_known CHECK (
        decision_marker IS NULL OR decision_marker IN ('approval_decider', 'migration_034')
    ) NOT VALID;
ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_decision_marker_known;

ALTER TABLE approval_requests DROP CONSTRAINT IF EXISTS approval_allow_sealed;
ALTER TABLE approval_requests
    ADD CONSTRAINT approval_allow_sealed CHECK (
        status NOT IN ('approved', 'allowed_for_session')
        OR (
            decision_marker IS NOT NULL
            AND allow_admits_until IS NOT NULL
            AND decision_seal IS NOT NULL
        )
    ) NOT VALID;
ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_allow_sealed;

CREATE INDEX IF NOT EXISTS idx_approval_requests_open_hold
    ON approval_requests(requested_by, mcp_server, mcp_tool, args_digest)
    WHERE consumed_at IS NULL;
