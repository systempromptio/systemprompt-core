-- What a subject may do with a space (`document_id` NULL) or one of its
-- documents. `level`: 0 none, 1 read, 2 write, 3 manage. A document adds its
-- own grants to what it inherits, an own grant replaces the inherited level
-- of its subject, and `none` takes the subject's inherited access away for
-- the document and below.
CREATE TABLE IF NOT EXISTS knowledge_grants (
    id           TEXT PRIMARY KEY,
    space_id     TEXT NOT NULL REFERENCES knowledge_spaces(id) ON DELETE CASCADE,
    document_id  TEXT,
    subject_kind TEXT NOT NULL CHECK (subject_kind IN ('user', 'role', 'group')),
    subject_id   TEXT NOT NULL CHECK (length(subject_id) BETWEEN 1 AND 255),
    level        SMALLINT NOT NULL CHECK (level BETWEEN 0 AND 3),
    granted_by   TEXT,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE NULLS NOT DISTINCT (space_id, document_id, subject_kind, subject_id),
    FOREIGN KEY (space_id, document_id) REFERENCES knowledge_documents(space_id, id) ON DELETE CASCADE
);
