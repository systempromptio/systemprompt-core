-- One variant per document and language: the Markdown body, the free front
-- matter and the typed property values. `content_hash` identifies what the
-- indexer reads, `indexed_hash` the content the variant's chunks were cut
-- from (NULL until it is indexed, and again once it is purged), and
-- `revision` counts the writes of this variant.
CREATE TABLE IF NOT EXISTS knowledge_variants (
    document_id  TEXT NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    lang         TEXT NOT NULL,
    title        TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 500),
    description  TEXT NOT NULL DEFAULT '',
    body         TEXT NOT NULL DEFAULT '',
    front_matter JSONB NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(front_matter) = 'object'),
    properties   JSONB NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(properties) = 'object'),
    content_hash TEXT NOT NULL,
    indexed_hash TEXT,
    revision     INTEGER NOT NULL DEFAULT 1,
    updated_by   TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (document_id, lang)
);
