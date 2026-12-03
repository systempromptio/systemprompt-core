-- One-shot approvals of a live page's write, each bound to the viewer, the
-- document, the server, the tool and the hash of the input, and spent by the
-- call that presents it. Expired rows are dropped whenever one is written.
CREATE TABLE IF NOT EXISTS live_page_approvals (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    document_id UUID NOT NULL,
    server TEXT NOT NULL,
    tool TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_live_page_approvals_expiry
    ON live_page_approvals (expires_at);
