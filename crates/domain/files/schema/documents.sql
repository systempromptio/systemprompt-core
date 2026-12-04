CREATE TABLE IF NOT EXISTS documents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    folder_id UUID REFERENCES document_folders(id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (length(name) > 0),
    format TEXT NOT NULL CHECK (format IN ('docx', 'xlsx', 'pptx', 'odt', 'ods', 'odp', 'html', 'markdown', 'text', 'file')),
    mime_type TEXT NOT NULL,
    head_revision_id UUID,
    template_id TEXT,
    owner_user_id VARCHAR(255) NOT NULL,
    created_by VARCHAR(255) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    deleted_at TIMESTAMPTZ,
    trashed_by VARCHAR(255),
    agent_cap TEXT CHECK (agent_cap IN ('none', 'read', 'comment', 'suggest', 'edit')),
    created_by_agent TEXT CHECK (created_by_agent IS NULL OR length(created_by_agent) BETWEEN 1 AND 64),
    agent_content BOOLEAN NOT NULL DEFAULT false
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_child_name
    ON documents (folder_id, name)
    WHERE folder_id IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_root_name
    ON documents (owner_user_id, name)
    WHERE folder_id IS NULL AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_documents_updated
    ON documents (updated_at DESC, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_documents_owner_updated
    ON documents (owner_user_id, updated_at DESC, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_documents_folder_id
    ON documents (folder_id) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_documents_deleted_at
    ON documents (deleted_at) WHERE deleted_at IS NOT NULL;

-- A root document that changes owner keeps its name unless the new owner
-- already holds a root document of that name; it is then renamed "<name> (from
-- <previous owner>)", with " (2)", " (3)", ... appended while that too is
-- taken. An account merge hands every root document over in one statement, so
-- the rename happens in the merge's own transaction and a clash never halts it.
CREATE OR REPLACE FUNCTION document_root_handover_name()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    base TEXT := NEW.name || ' (from ' || OLD.owner_user_id || ')';
    candidate TEXT := NEW.name;
    attempt INTEGER := 1;
BEGIN
    WHILE EXISTS (
        SELECT 1 FROM documents d
        WHERE d.owner_user_id = NEW.owner_user_id
          AND d.folder_id IS NULL
          AND d.deleted_at IS NULL
          AND d.name = candidate
          AND d.id <> NEW.id
    ) LOOP
        candidate := CASE WHEN attempt = 1 THEN base ELSE base || ' (' || attempt || ')' END;
        attempt := attempt + 1;
    END LOOP;
    NEW.name := candidate;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS document_root_handover_name ON documents;
CREATE TRIGGER document_root_handover_name
    BEFORE UPDATE OF owner_user_id ON documents
    FOR EACH ROW
    WHEN (OLD.owner_user_id IS DISTINCT FROM NEW.owner_user_id
          AND NEW.folder_id IS NULL
          AND NEW.deleted_at IS NULL)
    EXECUTE FUNCTION document_root_handover_name();
