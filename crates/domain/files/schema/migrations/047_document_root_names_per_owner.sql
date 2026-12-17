-- A root folder or document name is unique per owner, not per instance.
--
-- The name indexes treated a NULL parent as one value, so the first person to
-- create a root "Artifacts" refused that name to everyone else, and the
-- refusal disclosed a folder the caller cannot see. Children stay unique per
-- parent; roots become unique per owner. Both new indexes are narrower than
-- the ones they replace, so every existing row satisfies them.

DROP INDEX IF EXISTS uq_document_folders_parent_name;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_parent_name
    ON document_folders (parent_id, name)
    WHERE deleted_at IS NULL AND parent_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_root_name
    ON document_folders (owner_user_id, name)
    WHERE deleted_at IS NULL AND parent_id IS NULL;

DROP INDEX IF EXISTS uq_documents_folder_name;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_folder_name
    ON documents (folder_id, name)
    WHERE deleted_at IS NULL AND folder_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_root_name
    ON documents (owner_user_id, name)
    WHERE deleted_at IS NULL AND folder_id IS NULL;
