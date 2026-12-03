//! The rows a page and its viewers hold: the manifest and the consents.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgPool;
use sqlx::types::Json;
use systemprompt_identifiers::{DocumentId, UserId};
use systemprompt_models::documents::live_pages::Capabilities;

use crate::live_pages::{ConsentRecord, StoredManifest};

struct ManifestRow {
    capabilities: Json<Capabilities>,
    contract_version: String,
}

pub(super) async fn set_manifest(
    pool: &PgPool,
    document: &DocumentId,
    manifest: &StoredManifest,
    declared_by: &UserId,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO live_page_manifests
                (document_id, capabilities, contract_version, declared_by)
           VALUES ($1::text::uuid, $2, $3, $4)
           ON CONFLICT (document_id) DO UPDATE
              SET capabilities = EXCLUDED.capabilities,
                  contract_version = EXCLUDED.contract_version,
                  declared_by = EXCLUDED.declared_by,
                  declared_at = CURRENT_TIMESTAMP"#,
        document as _,
        Json(&manifest.capabilities) as _,
        manifest.contract_version,
        declared_by as _,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn delete_manifest(
    pool: &PgPool,
    document: &DocumentId,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM live_page_manifests WHERE document_id = $1::text::uuid",
        document as _,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn find_manifest(
    pool: &PgPool,
    document: &DocumentId,
) -> Result<Option<StoredManifest>, sqlx::Error> {
    let row = sqlx::query_as!(
        ManifestRow,
        r#"SELECT capabilities AS "capabilities: Json<Capabilities>", contract_version
             FROM live_page_manifests
            WHERE document_id = $1::text::uuid"#,
        document as _,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| StoredManifest {
        capabilities: row.capabilities.0,
        contract_version: row.contract_version,
    }))
}

pub(super) async fn list_consents(
    pool: &PgPool,
    user: &UserId,
    document: &DocumentId,
) -> Result<Vec<ConsentRecord>, sqlx::Error> {
    sqlx::query_as!(
        ConsentRecord,
        r#"SELECT scope, granted
             FROM live_page_consents
            WHERE user_id = $1 AND document_id = $2::text::uuid
            ORDER BY scope"#,
        user as _,
        document as _,
    )
    .fetch_all(pool)
    .await
}

pub(super) async fn set_consent(
    pool: &PgPool,
    user: &UserId,
    document: &DocumentId,
    consent: &ConsentRecord,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO live_page_consents (user_id, document_id, scope, granted)
           VALUES ($1, $2::text::uuid, $3, $4)
           ON CONFLICT (user_id, document_id, scope) DO UPDATE
              SET granted = EXCLUDED.granted,
                  decided_at = CURRENT_TIMESTAMP"#,
        user as _,
        document as _,
        consent.scope,
        consent.granted,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn delete_consent(
    pool: &PgPool,
    user: &UserId,
    document: &DocumentId,
    scope: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"DELETE FROM live_page_consents
            WHERE user_id = $1 AND document_id = $2::text::uuid AND scope = $3"#,
        user as _,
        document as _,
        scope,
    )
    .execute(pool)
    .await?;
    Ok(())
}
