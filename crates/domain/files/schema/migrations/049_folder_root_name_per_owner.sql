-- A root folder's name is unique among its owner's root folders, not across
-- the installation: a caller creating a root folder learns nothing about
-- another user's root folders it cannot see. A folder's name stays unique
-- among its siblings under one parent.
--
-- The old index treated every root folder as a sibling of every other
-- (NULLS NOT DISTINCT on parent_id). Rows that satisfied it satisfy both
-- replacements, so building them cannot fail.

DROP INDEX IF EXISTS uq_document_folders_parent_name;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_child_name
    ON document_folders (parent_id, name)
    WHERE parent_id IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_root_name
    ON document_folders (owner_user_id, name)
    WHERE parent_id IS NULL AND deleted_at IS NULL;

-- A root folder that changes owner keeps its name unless the new owner already
-- holds a root folder of that name; it is then renamed "<name> (from <previous
-- owner>)", with " (2)", " (3)", ... appended while that too is taken. An
-- account merge hands every root folder over in one statement, so the rename
-- happens in the merge's own transaction and a clash never halts it.
CREATE OR REPLACE FUNCTION document_folder_root_handover_name()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    base TEXT := NEW.name || ' (from ' || OLD.owner_user_id || ')';
    candidate TEXT := NEW.name;
    attempt INTEGER := 1;
BEGIN
    WHILE EXISTS (
        SELECT 1 FROM document_folders f
        WHERE f.owner_user_id = NEW.owner_user_id
          AND f.parent_id IS NULL
          AND f.deleted_at IS NULL
          AND f.name = candidate
          AND f.id <> NEW.id
    ) LOOP
        candidate := CASE WHEN attempt = 1 THEN base ELSE base || ' (' || attempt || ')' END;
        attempt := attempt + 1;
    END LOOP;
    NEW.name := candidate;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS document_folder_root_handover_name ON document_folders;
CREATE TRIGGER document_folder_root_handover_name
    BEFORE UPDATE OF owner_user_id ON document_folders
    FOR EACH ROW
    WHEN (OLD.owner_user_id IS DISTINCT FROM NEW.owner_user_id
          AND NEW.parent_id IS NULL
          AND NEW.deleted_at IS NULL)
    EXECUTE FUNCTION document_folder_root_handover_name();
