-- A root document's name is unique among its owner's root documents, not
-- across the installation: a caller creating, renaming, moving or restoring a
-- document at the root learns nothing about another user's root documents it
-- cannot see. A document's name stays unique among the documents of one
-- folder.
--
-- The old index treated every root document as a sibling of every other
-- (NULLS NOT DISTINCT on folder_id). Rows that satisfied it satisfy both
-- replacements, so building them cannot fail.

DROP INDEX IF EXISTS uq_documents_folder_name;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_child_name
    ON documents (folder_id, name)
    WHERE folder_id IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_root_name
    ON documents (owner_user_id, name)
    WHERE folder_id IS NULL AND deleted_at IS NULL;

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
