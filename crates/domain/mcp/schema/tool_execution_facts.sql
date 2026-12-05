-- `tool_execution_facts`: the extension-readable surface over the tool-call
-- ledger, every `tool_call_ledger` column plus the execution's own context
-- and trace ids (the ledger coalesces them with the request's), the payload
-- digest of the artifact or else the execution, and the execution's raw
-- input. The column list is published in scripts/extension-readable-views.txt.
-- Replaced in place: a change that drops, renames or reorders a column ships
-- a migration that drops the view first. It depends on `tool_call_ledger`: a
-- migration that drops that view, or alters the type of a column read here,
-- drops `tool_execution_facts` first.
CREATE OR REPLACE VIEW tool_execution_facts AS
SELECT
    l.ai_tool_call_id, l.intent_id, l.request_id, l.mcp_execution_id,
    l.artifact_id, l.user_id, l.session_id, l.context_id, l.trace_id,
    l.client_kind, l.tool_name, l.server_name, l.intended_at, l.executed_at,
    l.completed_at, l.execution_time_ms, l.execution_status, l.error_message,
    l.source, l.correlation, l.artifact_type, l.artifact_title,
    l.is_structured, l.has_ui_resource, l.is_error, l.payload_bytes,
    l.secret_redactions, l.state, l.occurred_at, l.is_builtin,
    l.input_summary, l.artifact_kind, l.args_validity, l.args_error_path,
    x.context_id AS execution_context_id,
    x.trace_id AS execution_trace_id,
    COALESCE(a.payload_sha256, x.payload_sha256) AS payload_sha256,
    x.input AS execution_input
FROM tool_call_ledger l
LEFT JOIN mcp_tool_executions x ON x.mcp_execution_id = l.mcp_execution_id
LEFT JOIN mcp_artifacts a ON a.artifact_id = l.artifact_id;
