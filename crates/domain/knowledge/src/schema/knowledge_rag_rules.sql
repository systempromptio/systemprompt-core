-- Eligibility for the retrieval index, denied by default: a document whose
-- `rag_mode` is `default` is indexed only when the first active rule that
-- matches it, in `sequence` order, says `include`.
CREATE TABLE IF NOT EXISTS knowledge_rag_rules (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    sequence    INTEGER NOT NULL DEFAULT 10,
    active      BOOLEAN NOT NULL DEFAULT true,
    scope       TEXT NOT NULL DEFAULT 'all' CHECK (scope IN ('all', 'space', 'document')),
    space_id    TEXT REFERENCES knowledge_spaces(id) ON DELETE CASCADE,
    document_id TEXT REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    mode        TEXT NOT NULL DEFAULT 'exclude' CHECK (mode IN ('include', 'exclude')),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (
        (scope = 'all' AND space_id IS NULL AND document_id IS NULL)
        OR (scope = 'space' AND space_id IS NOT NULL AND document_id IS NULL)
        OR (scope = 'document' AND space_id IS NULL AND document_id IS NOT NULL)
    )
);
