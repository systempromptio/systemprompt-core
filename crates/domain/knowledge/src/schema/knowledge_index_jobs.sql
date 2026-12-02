-- The indexing queue: one job per variant content, so enqueueing a content
-- hash already queued, running or done is a no-op.
CREATE TABLE IF NOT EXISTS knowledge_index_jobs (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    document_id  TEXT NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    lang         TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    state        TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'running', 'done', 'failed')),
    attempts     INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (document_id, lang, content_hash)
);

CREATE INDEX IF NOT EXISTS idx_knowledge_index_jobs_pending
    ON knowledge_index_jobs(created_at) WHERE state = 'pending';
