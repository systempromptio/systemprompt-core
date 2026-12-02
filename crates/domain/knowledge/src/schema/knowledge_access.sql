-- The access closure: every subject that reaches a document, at its level
-- after inheritance. Retrieval reads only this table, so it is rewritten in
-- the same transaction as the grant change or move that alters it.
CREATE TABLE IF NOT EXISTS knowledge_access (
    document_id  TEXT NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    subject_kind TEXT NOT NULL CHECK (subject_kind IN ('user', 'role', 'group')),
    subject_id   TEXT NOT NULL,
    level        SMALLINT NOT NULL CHECK (level BETWEEN 1 AND 3),
    PRIMARY KEY (document_id, subject_kind, subject_id)
);

CREATE INDEX IF NOT EXISTS idx_knowledge_access_subject
    ON knowledge_access(subject_kind, subject_id, document_id);
