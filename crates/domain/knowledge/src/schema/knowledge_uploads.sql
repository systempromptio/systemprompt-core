-- One upload slot: issued to one person, it takes one upload of the file
-- before `expires_at` (`received_at`), then one adoption as a file of a
-- document by that same person (`consumed_at`). The bytes live in core's
-- file storage; `mimetype` is detected from the bytes.
CREATE TABLE IF NOT EXISTS knowledge_uploads (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at  TIMESTAMPTZ NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    received_at TIMESTAMPTZ,
    storage_ref TEXT,
    size_bytes  BIGINT CHECK (size_bytes IS NULL OR size_bytes >= 0),
    sha256      TEXT,
    mimetype    TEXT,
    consumed_at TIMESTAMPTZ
);
