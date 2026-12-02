-- The retrieval index of a variant. `search_vector` is derived from the clean
-- `content` with the variant language's text-search configuration. The
-- `embedding` column and its index are added by `knowledge_enable_vectors()`
-- only where pgvector is available, so an instance without it still boots.
-- `embedding_fingerprint` (`provider:model:dims`) names the configuration
-- that produced the vector.
CREATE TABLE IF NOT EXISTS knowledge_chunks (
    id                    TEXT PRIMARY KEY,
    document_id           TEXT NOT NULL,
    lang                  TEXT NOT NULL,
    sequence              INTEGER NOT NULL,
    heading_path          TEXT NOT NULL DEFAULT '',
    content               TEXT NOT NULL,
    content_hash          TEXT NOT NULL,
    synopsis              TEXT,
    synopsis_hash         TEXT,
    context_hash          TEXT,
    fts_config            REGCONFIG NOT NULL DEFAULT 'simple',
    search_vector         TSVECTOR GENERATED ALWAYS AS (to_tsvector(fts_config, content)) STORED,
    embedding_fingerprint TEXT,
    embedded_at           TIMESTAMPTZ,
    has_error             BOOLEAN NOT NULL DEFAULT false,
    synopsis_error        BOOLEAN NOT NULL DEFAULT false,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (document_id, lang, sequence),
    FOREIGN KEY (document_id, lang) REFERENCES knowledge_variants(document_id, lang) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_knowledge_chunks_search_vector
    ON knowledge_chunks USING gin (search_vector);

CREATE INDEX IF NOT EXISTS idx_knowledge_chunks_pending
    ON knowledge_chunks(id) WHERE embedded_at IS NULL;
