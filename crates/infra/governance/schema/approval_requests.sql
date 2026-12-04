-- Calls held for a human decision by the `require_approval` governance policy.
--
-- The row is the rendezvous point between two processes: the MCP server that
-- parked the call blocks on it, and the admin console resolves it. Keyed by
-- `call_id` rather than a fresh uuid because `GovernancePolicy::evaluate` is
-- contractually idempotent per call — a retried MRTR round for the same call
-- must find the row it already created, not open a second approval.
CREATE TABLE IF NOT EXISTS approval_requests (
    call_id TEXT PRIMARY KEY,
    tool_name TEXT NOT NULL,
    server_name TEXT NOT NULL,
    -- The exact arguments the approver is authorising. `args_digest` binds the
    -- decision to them: a retry that changes the payload after approval no
    -- longer matches and is re-held rather than silently executing.
    arguments JSONB NOT NULL DEFAULT '{}'::jsonb,
    args_digest TEXT NOT NULL,
    requested_by TEXT NOT NULL,
    session_id TEXT,
    trace_id TEXT,
    rule TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    approver_id TEXT,
    approver_username TEXT,
    decided_at TIMESTAMPTZ,
    decision_note TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- The session that holds the call, set by the instance (never read from a
    -- session's event log, which a role or a device writes). NULL for a call
    -- no session holds.
    context_id TEXT,
    -- The managed MCP server and its tool a remote role's held call would run:
    -- the server's id as the MCP proxy resolves it and the tool name as the
    -- tools/call frame carries it. Both or neither; a held call without them
    -- never admits a call at the proxy.
    mcp_server TEXT,
    mcp_tool TEXT,
    -- When the remote role's tools/call that spent this allow passed the MCP
    -- proxy. NULL until spent; only an allowed call can be spent, and only
    -- once.
    consumed_at TIMESTAMPTZ,
    -- An approver, a timestamp and a note only make sense once a decision has
    -- been taken; a 'pending' row carrying them would be unexplainable.
    CONSTRAINT approval_decided_fields CHECK (
        (status = 'pending' AND approver_id IS NULL AND decided_at IS NULL)
        OR (status <> 'pending')
    ),
    -- 'allowed_for_session' records an "allow for this session" decision; a
    -- person's decision names its decider, and 'expired' (set by the instance)
    -- names only when.
    CONSTRAINT approval_requests_status_check
        CHECK (status IN ('pending', 'approved', 'denied', 'expired', 'allowed_for_session')),
    CONSTRAINT approval_decider_recorded CHECK (
        status = 'pending'
        OR (status = 'expired' AND decided_at IS NOT NULL)
        OR (approver_id IS NOT NULL AND decided_at IS NOT NULL)
    ),
    CONSTRAINT approval_held_target_whole CHECK (
        (mcp_server IS NULL) = (mcp_tool IS NULL)
    ),
    CONSTRAINT approval_consumed_when_allowed CHECK (
        consumed_at IS NULL OR status IN ('approved', 'allowed_for_session')
    )
);

CREATE INDEX IF NOT EXISTS idx_approval_requests_status ON approval_requests(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_approval_requests_requester ON approval_requests(requested_by);
CREATE INDEX IF NOT EXISTS idx_approval_requests_trace ON approval_requests(trace_id);
CREATE INDEX IF NOT EXISTS idx_approval_requests_context
    ON approval_requests(context_id) WHERE context_id IS NOT NULL;
