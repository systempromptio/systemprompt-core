CREATE TABLE IF NOT EXISTS document_folders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    parent_id UUID REFERENCES document_folders(id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (length(name) > 0),
    ancestor_ids UUID[] NOT NULL DEFAULT '{}',
    owner_user_id VARCHAR(255) NOT NULL,
    created_by VARCHAR(255) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    deleted_at TIMESTAMPTZ,
    agent_edit_policy TEXT NOT NULL DEFAULT 'direct' CHECK (agent_edit_policy IN ('direct', 'propose')),
    agent_cap TEXT CHECK (agent_cap IN ('none', 'read', 'comment', 'suggest', 'edit')),
    inherit_grants BOOLEAN NOT NULL DEFAULT true
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_child_name
    ON document_folders (parent_id, name)
    WHERE parent_id IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_root_name
    ON document_folders (owner_user_id, name)
    WHERE parent_id IS NULL AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_document_folders_ancestor_ids
    ON document_folders USING gin (ancestor_ids);
CREATE INDEX IF NOT EXISTS idx_document_folders_owner
    ON document_folders (owner_user_id) WHERE deleted_at IS NULL;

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

-- The folders whose grants reach a folder and the documents in it, nearest
-- first: the folder, then each folder above it, stopping after the nearest
-- one (the folder itself included) whose inherit_grants is false.
CREATE OR REPLACE FUNCTION document_folder_grant_chain(folder UUID)
RETURNS UUID[]
LANGUAGE sql STABLE
AS $$
    SELECT COALESCE(
        (SELECT array_agg(u.folder_id ORDER BY u.ord DESC)
         FROM document_folders f
         CROSS JOIN LATERAL unnest(f.ancestor_ids || f.id) WITH ORDINALITY AS u(folder_id, ord)
         WHERE f.id = folder
           AND u.ord >= COALESCE(
               (SELECT max(v.ord)
                FROM unnest(f.ancestor_ids || f.id) WITH ORDINALITY AS v(folder_id, ord)
                JOIN document_folders a ON a.id = v.folder_id
                WHERE NOT a.inherit_grants),
               1)),
        '{}'::uuid[])
$$;
