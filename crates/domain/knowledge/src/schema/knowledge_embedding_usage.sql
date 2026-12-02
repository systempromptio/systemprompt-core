-- What each embedding request cost: one row per billed request.
CREATE TABLE IF NOT EXISTS knowledge_embedding_usage (
    id                BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    fingerprint       TEXT NOT NULL,
    inputs            INTEGER NOT NULL,
    input_tokens      BIGINT NOT NULL,
    cost_microdollars BIGINT NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_knowledge_embedding_usage_created
    ON knowledge_embedding_usage(created_at);
