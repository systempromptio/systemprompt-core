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
