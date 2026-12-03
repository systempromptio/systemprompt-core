-- Per viewer, document and scope (`mcp:<server>`), the viewer's standing
-- answer: granted or denied, and when. No row is "not asked yet".
CREATE TABLE IF NOT EXISTS live_page_consents (
    user_id TEXT NOT NULL,
    document_id UUID NOT NULL,
    scope TEXT NOT NULL CHECK (length(scope) > 0),
    granted BOOLEAN NOT NULL,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, document_id, scope)
);
