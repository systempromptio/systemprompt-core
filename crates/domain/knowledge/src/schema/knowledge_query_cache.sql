-- Query embeddings keyed by a hash of provider, model and normalised query.
-- The vector is kept as REAL[] so the table needs no pgvector; the search
-- casts it when the vector arm is on. Unused rows age out.
CREATE TABLE IF NOT EXISTS knowledge_query_cache (
    query_hash TEXT PRIMARY KEY,
    query_text TEXT NOT NULL,
    provider   TEXT NOT NULL,
    model      TEXT NOT NULL,
    embedding  REAL[] NOT NULL,
    hits       INTEGER NOT NULL DEFAULT 0,
    last_used  TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_knowledge_query_cache_last_used
    ON knowledge_query_cache(last_used);
