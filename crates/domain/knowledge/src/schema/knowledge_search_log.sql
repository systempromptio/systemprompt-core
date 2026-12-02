-- One row per search or answer, counts only: no person, no device, no
-- address. `document_ids` are the documents returned or cited.
CREATE TABLE IF NOT EXISTS knowledge_search_log (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind         TEXT NOT NULL CHECK (kind IN ('search', 'answer')),
    query_text   TEXT NOT NULL,
    space_id     TEXT,
    document_ids TEXT[] NOT NULL DEFAULT '{}',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_knowledge_search_log_created
    ON knowledge_search_log(created_at);
