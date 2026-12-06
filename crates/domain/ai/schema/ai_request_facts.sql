-- `ai_request_facts`: the extension-readable surface over `ai_requests`,
-- one row per gateway request with no product classification applied. An
-- extension's own views build on it instead of reading the tables, and the
-- column list is published in scripts/extension-readable-views.txt.
-- `offers_tools` is whether the request offered a tool catalog;
-- `thread_requests` counts the requests sharing the row's context and
-- gateway conversation (a NULL conversation is one thread per context).
-- The scoping columns (user, session, client session, context, actor) are
-- carried so a consumer filters exactly as it would on the table. Replaced in
-- place: a change that drops, renames or reorders a column ships a migration
-- that drops the view first.
CREATE OR REPLACE VIEW ai_request_facts AS
SELECT
    r.id, r.user_id, r.session_id, r.client_session_id, r.context_id,
    r.gateway_conversation_id, r.trace_id, r.provider, r.model, r.client_kind,
    r.client_attestation, r.status, r.max_tokens, r.input_tokens, r.output_tokens,
    r.cost_microdollars, r.latency_ms, r.created_at, r.completed_at,
    r.request_kind, r.actor_kind,
    (p.offered_tools_sha256 IS NOT NULL) AS offers_tools,
    COUNT(*) OVER (PARTITION BY r.context_id, r.gateway_conversation_id)::bigint
        AS thread_requests
FROM ai_requests r
LEFT JOIN ai_request_payloads p ON p.ai_request_id = r.id;
