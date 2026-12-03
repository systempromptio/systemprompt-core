-- A file of one document, serving every language of it. Markdown names it
-- `asset://<id>`. `upload_id` names the upload slot it was adopted from and
-- is NULL for a file attached directly. `created_by` is kept as written,
-- so the record outlives the account that attached it.
CREATE TABLE IF NOT EXISTS knowledge_assets (
    id          TEXT PRIMARY KEY,
    document_id TEXT NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 255),
    mimetype    TEXT NOT NULL,
    size_bytes  BIGINT NOT NULL CHECK (size_bytes >= 0),
    sha256      TEXT NOT NULL,
    storage_ref TEXT NOT NULL,
    upload_id   TEXT UNIQUE,
    created_by  TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    trashed_at  TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_knowledge_assets_document ON knowledge_assets(document_id);

CREATE INDEX IF NOT EXISTS idx_knowledge_assets_sha256 ON knowledge_assets(sha256);
