-- A file of one document. `lang` is the variant it belongs to, or NULL when
-- it serves every language. Markdown names it `asset://<id>`.
CREATE TABLE IF NOT EXISTS knowledge_assets (
    id          TEXT PRIMARY KEY,
    document_id TEXT NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    lang        TEXT,
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 255),
    mimetype    TEXT NOT NULL,
    size_bytes  BIGINT NOT NULL CHECK (size_bytes >= 0),
    sha256      TEXT NOT NULL,
    storage_ref TEXT NOT NULL,
    upload_id   TEXT NOT NULL UNIQUE,
    created_by  TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    trashed_at  TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_knowledge_assets_document ON knowledge_assets(document_id);
