-- Every write of a variant, appended in the same transaction and never
-- updated. `author_id` carries no foreign key so the history outlives the
-- account that wrote it.
CREATE TABLE IF NOT EXISTS knowledge_revisions (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    document_id  TEXT NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    lang         TEXT NOT NULL,
    revision     INTEGER NOT NULL,
    title        TEXT NOT NULL,
    description  TEXT NOT NULL,
    body         TEXT NOT NULL,
    front_matter JSONB NOT NULL,
    properties   JSONB NOT NULL,
    content_hash TEXT NOT NULL,
    author_id    TEXT,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (document_id, lang, revision)
);

CREATE OR REPLACE FUNCTION knowledge_revisions_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'knowledge_revisions is append-only';
END
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_knowledge_revisions_append_only ON knowledge_revisions;
CREATE TRIGGER trg_knowledge_revisions_append_only BEFORE UPDATE ON knowledge_revisions
    FOR EACH ROW EXECUTE FUNCTION knowledge_revisions_append_only();
