-- One row per MCP tool call a live page asked the broker to make as the
-- person viewing it: who, which document, which server and tool, the
-- outcome (`ok`, `cached` or the refusal's error key), how long it took,
-- the hash of its input and the path that admitted it (`read` without an
-- approval, `approved` on one; null when refused before it ran). Never the
-- call's input or its result. Append-only and without foreign
-- keys, so the trail outlives the document and the person it names.
CREATE TABLE IF NOT EXISTS live_page_tool_calls (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL,
    document_id UUID NOT NULL,
    server TEXT NOT NULL,
    tool TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK (length(outcome) > 0),
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    input_hash TEXT,
    path TEXT CHECK (path IN ('read', 'approved')),
    called_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_live_page_tool_calls_document
    ON live_page_tool_calls (document_id, called_at DESC);

CREATE INDEX IF NOT EXISTS idx_live_page_tool_calls_user
    ON live_page_tool_calls (user_id, called_at DESC);
