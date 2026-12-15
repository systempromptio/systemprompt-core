-- Root names are unique per owner, not across the instance. A folder or a
-- document with no parent was held to (parent_id, name) NULLS NOT DISTINCT,
-- so the first person to create a root "Artifacts" took the name for
-- everyone: every other person got FolderNameTaken for a folder they cannot
-- see, and the refusal told them it exists. Inside a folder nothing changes.
-- Same DDL as schema/document_folders.sql and schema/documents.sql.
--
-- The new root indexes are narrower than the old ones (owner and name instead
-- of name alone), so every existing row satisfies them.

DROP INDEX IF EXISTS uq_document_folders_parent_name;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_parent_name
    ON document_folders (parent_id, name)
    WHERE deleted_at IS NULL AND parent_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_document_folders_root_owner_name
    ON document_folders (owner_user_id, name)
    WHERE deleted_at IS NULL AND parent_id IS NULL;

DROP INDEX IF EXISTS uq_documents_folder_name;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_folder_name
    ON documents (folder_id, name)
    WHERE deleted_at IS NULL AND folder_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_documents_root_owner_name
    ON documents (owner_user_id, name)
    WHERE deleted_at IS NULL AND folder_id IS NULL;
