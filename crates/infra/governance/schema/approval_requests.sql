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
    -- When the window in which an allow can be spent ends, counted from the
    -- decision; NULL on every row that is not an allow.
    allow_admits_until TIMESTAMPTZ,
    -- Which writer recorded the decision: 'approval_decider' for the
    -- instance's approval decider, 'migration_034' for an allow recorded
    -- before allows were sealed (never spendable).
    decision_marker TEXT,
    -- The decider's keyed seal over the call id, the status, the requester,
    -- the session, the managed MCP server and tool, the held input's digest,
    -- the approver, the decision time and allow_admits_until. A spend and a
    -- standing grant verify it, so a row edited without the key is neither
    -- spent nor honoured.
    decision_seal TEXT,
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
    ),
    CONSTRAINT approval_decision_marker_known CHECK (
        decision_marker IS NULL OR decision_marker IN ('approval_decider', 'migration_034')
    ),
    -- An allow carries its writer, its window and its seal; a raw UPDATE that
    -- sets only the status fails here.
    CONSTRAINT approval_allow_sealed CHECK (
        status NOT IN ('approved', 'allowed_for_session')
        OR (
            decision_marker IS NOT NULL
            AND allow_admits_until IS NOT NULL
            AND decision_seal IS NOT NULL
        )
    )
);

CREATE INDEX IF NOT EXISTS idx_approval_requests_status ON approval_requests(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_approval_requests_requester ON approval_requests(requested_by);
CREATE INDEX IF NOT EXISTS idx_approval_requests_trace ON approval_requests(trace_id);
CREATE INDEX IF NOT EXISTS idx_approval_requests_context
    ON approval_requests(context_id) WHERE context_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_approval_requests_open_hold
    ON approval_requests(requested_by, mcp_server, mcp_tool, args_digest)
    WHERE consumed_at IS NULL;
