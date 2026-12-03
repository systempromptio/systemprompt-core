//! Whether a folder takes the grants of the folders above it, and the chain
//! of folders whose grants reach a folder once that is applied.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentFolderId;

use super::folders::DocumentFolderRepository;
use super::rows::RepoResult;

impl DocumentFolderRepository {
    pub async fn grant_chain(&self, id: &DocumentFolderId) -> RepoResult<Vec<DocumentFolderId>> {
        Ok(sqlx::query_scalar!(
            r#"SELECT document_folder_grant_chain($1::text::uuid)::text[]
                   AS "chain!: Vec<DocumentFolderId>""#,
            id as _,
        )
        .fetch_one(self.pools.authz())
        .await?)
    }

    pub async fn find_inherit_grants(&self, id: &DocumentFolderId) -> RepoResult<Option<bool>> {
        Ok(sqlx::query_scalar!(
            r#"SELECT inherit_grants FROM document_folders
               WHERE id = $1::text::uuid AND deleted_at IS NULL"#,
            id as _,
        )
        .fetch_optional(self.pools.authz())
        .await?)
    }

    pub async fn set_inherit_grants(
        &self,
        id: &DocumentFolderId,
        inherit: bool,
    ) -> RepoResult<bool> {
        let result = sqlx::query!(
            r#"UPDATE document_folders SET inherit_grants = $2, updated_at = now()
               WHERE id = $1::text::uuid AND deleted_at IS NULL"#,
            id as _,
            inherit,
        )
        .execute(&*self.pools.write)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}
