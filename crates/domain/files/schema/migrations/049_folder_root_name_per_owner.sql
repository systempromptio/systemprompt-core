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
