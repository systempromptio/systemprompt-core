CREATE TABLE IF NOT EXISTS ai_requests (
    id TEXT PRIMARY KEY,
    request_id VARCHAR(255) NOT NULL UNIQUE,
    user_id VARCHAR(255) NOT NULL,
    session_id VARCHAR(255) REFERENCES user_sessions(session_id) ON DELETE SET NULL,
    task_id TEXT,
    context_id VARCHAR(255) NOT NULL,
    gateway_conversation_id VARCHAR(255),
    client_session_id TEXT,
    provider_request_id VARCHAR(255),
    trace_id VARCHAR(255),
    mcp_execution_id VARCHAR(255),
    provider TEXT,
    served_provider TEXT,
    credential TEXT,
    endpoint TEXT,
    model TEXT,
    requested_model TEXT,
    system_prompt_override TEXT,
    memory_recall TEXT,
    history_request_id TEXT,
    history_len INTEGER NOT NULL DEFAULT 0,
    message_chain_hash TEXT,
    route_match TEXT,
    temperature DOUBLE PRECISION,
    top_p DOUBLE PRECISION,
    max_tokens INTEGER,
    stop_sequences TEXT,
    tokens_used INTEGER,
    input_tokens INTEGER,
    output_tokens INTEGER,
    cost_microdollars BIGINT NOT NULL DEFAULT 0,
    latency_ms INTEGER,
    upstream_latency_ms INTEGER,
    finish_reason TEXT,
    cache_hit BOOLEAN NOT NULL DEFAULT FALSE,
    cache_read_tokens INTEGER,
    cache_creation_tokens INTEGER,
    reasoning_tokens INTEGER,
    is_streaming BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(255) NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'completed', 'failed', 'rejected')),
    error_message TEXT,
    accounting_failed_at TIMESTAMPTZ,
    accounting_error TEXT,
    usage_source TEXT NOT NULL DEFAULT 'reported'
        CONSTRAINT ai_requests_usage_source_check CHECK (usage_source IN ('reported', 'reservation')),
    actor_kind TEXT NOT NULL CHECK (actor_kind IN ('user', 'job', 'mcp')),
    actor_id TEXT NOT NULL CHECK (length(actor_id) > 0),
    traffic TEXT NOT NULL DEFAULT 'production'
        CONSTRAINT ai_requests_traffic_check CHECK (traffic IN ('production', 'evaluation')),
    request_kind TEXT NOT NULL DEFAULT 'turn'
        CONSTRAINT ai_requests_request_kind_check CHECK (request_kind IN ('turn', 'probe', 'utility')),
    client_kind TEXT NOT NULL DEFAULT 'unknown'
        CONSTRAINT ai_requests_client_kind_check CHECK (client_kind IN (
            'claude-code', 'claude-desktop', 'codex', 'opencode', 'hermes', 'pi', 'other', 'internal', 'unknown')),
    wire_protocol TEXT NOT NULL DEFAULT 'unknown'
        CONSTRAINT ai_requests_wire_protocol_check CHECK (wire_protocol IN (
            'anthropic.messages', 'openai.chat', 'openai.responses', 'internal', 'unknown')),
    client_attestation TEXT NOT NULL DEFAULT 'unknown'
        CONSTRAINT ai_requests_client_attestation_check CHECK (client_attestation IN (
            'host-token', 'bridge-secret', 'declared', 'native-marker', 'user-agent', 'none', 'internal', 'unknown')),
    message_count INTEGER NOT NULL DEFAULT 0,
    -- Stamped at admission: the request offered the model client tools.
    -- NULL = not yet projected (ai_request_tool_flag.sql).
    has_offered_tools BOOLEAN,
    instance_id VARCHAR(255),
    api_key_id TEXT,
    -- Whose account the upstream bills: 'user_key' is a personal subscription
    -- key the caller stored and 'user_subscription' the login their client
    -- presented, so the estimated cost of either never settles platform spend.
    billing_source TEXT NOT NULL DEFAULT 'platform'
        CONSTRAINT ai_requests_billing_source_check
        CHECK (billing_source IN ('platform', 'user_key', 'user_subscription')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    completed_at TIMESTAMPTZ,
    CONSTRAINT ai_requests_routed_has_provider
        CHECK (status = 'rejected' OR (provider IS NOT NULL AND model IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS idx_ai_requests_actor ON ai_requests(actor_kind, actor_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_status ON ai_requests(status);
CREATE INDEX IF NOT EXISTS idx_ai_requests_created_at ON ai_requests(created_at);
CREATE INDEX IF NOT EXISTS idx_ai_requests_task_id ON ai_requests(task_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_context_id ON ai_requests(context_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_gateway_conversation_id ON ai_requests(gateway_conversation_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_message_chain_hash ON ai_requests(message_chain_hash) WHERE message_chain_hash IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_ai_requests_client_session_kind ON ai_requests(client_session_id, request_kind);
CREATE INDEX IF NOT EXISTS idx_ai_requests_provider_request_id ON ai_requests(provider_request_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_trace_id ON ai_requests(trace_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_mcp_execution_id ON ai_requests(mcp_execution_id);
CREATE INDEX IF NOT EXISTS idx_ai_requests_cost ON ai_requests(cost_microdollars);

CREATE INDEX IF NOT EXISTS idx_ai_requests_user_created ON ai_requests(user_id, created_at);
CREATE INDEX IF NOT EXISTS idx_ai_requests_user_model ON ai_requests(user_id, model);
CREATE INDEX IF NOT EXISTS idx_ai_requests_provider_status ON ai_requests(provider, status);
CREATE INDEX IF NOT EXISTS idx_ai_requests_session_created ON ai_requests(session_id, created_at);
CREATE INDEX IF NOT EXISTS idx_ai_requests_api_key_created ON ai_requests(api_key_id, created_at);
