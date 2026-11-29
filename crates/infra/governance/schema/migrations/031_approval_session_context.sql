-- The session a held call belongs to, set by the instance when it opens or
-- records the call, and never from a session's own event log: a log carries
-- events a remote role or a device wrote, so linking a call through it let a
-- forged approval_requested event claim another user's call. NULL for a call
-- no session holds (an MCP server's own held calls). New nullable column, no
-- rewrite; the index serves the per-session pending counts.
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS context_id TEXT;

CREATE INDEX IF NOT EXISTS idx_approval_requests_context
    ON approval_requests(context_id) WHERE context_id IS NOT NULL;
