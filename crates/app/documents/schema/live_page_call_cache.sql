-- A read's result per viewer, document and call (the input hashed with its
-- keys sorted), kept until `expires_at`. Writes are never stored. A viewer's
-- expired rows are dropped whenever one of theirs is written.
CREATE TABLE IF NOT EXISTS live_page_call_cache (
    user_id TEXT NOT NULL,
    document_id UUID NOT NULL,
    server TEXT NOT NULL,
    tool TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    result JSONB NOT NULL,
    stored_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    expires_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, document_id, server, tool, input_hash)
);

CREATE INDEX IF NOT EXISTS idx_live_page_call_cache_expiry
    ON live_page_call_cache (user_id, expires_at);
