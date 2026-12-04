-- A held call a remote role's engine asked about names the managed MCP
-- server and the tool on it the call would run (mcp_server, mcp_tool: the
-- server's id as the MCP proxy resolves it and the tool name as the
-- tools/call frame carries it), both or neither. The proxy admits a role's
-- call against a held call only when both match exactly, and spends an allow
-- once: consumed_at records when, and only an allowed call can be spent.
-- New nullable columns, no rewrite; each CHECK is added NOT VALID and then
-- validated, and every existing row has all three columns NULL.
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS mcp_server TEXT;
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS mcp_tool TEXT;
ALTER TABLE approval_requests ADD COLUMN IF NOT EXISTS consumed_at TIMESTAMPTZ;

ALTER TABLE approval_requests DROP CONSTRAINT IF EXISTS approval_held_target_whole;
ALTER TABLE approval_requests
    ADD CONSTRAINT approval_held_target_whole CHECK (
        (mcp_server IS NULL) = (mcp_tool IS NULL)
    ) NOT VALID;
ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_held_target_whole;

ALTER TABLE approval_requests DROP CONSTRAINT IF EXISTS approval_consumed_when_allowed;
ALTER TABLE approval_requests
    ADD CONSTRAINT approval_consumed_when_allowed CHECK (
        consumed_at IS NULL OR status IN ('approved', 'allowed_for_session')
    ) NOT VALID;
ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_consumed_when_allowed;
