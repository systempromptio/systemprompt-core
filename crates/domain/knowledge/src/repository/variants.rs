//! Variants and their revisions.
//!
//! A write replaces the variant's whole content, checks it against the
//! space (language and property values), bumps the variant's revision,
//! appends the written content to `knowledge_revisions` and queues the
//! content for indexing, all in one transaction.
//! [`KnowledgeRepository::save_variant`] first compares the variant's revision
//! with the one the writer last read, under the document's row lock, and writes
//! nothing when it moved on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use sqlx::types::Json;
use systemprompt_identifiers::{ContentHash, KnowledgeDocumentId, KnowledgeSpaceId, UserId};

use super::KnowledgeRepository;
use super::rows::{RevisionRow, SpaceRow, VariantRow};
use crate::error::KnowledgeError;
use crate::model::exchange::KnowledgeSave;
use crate::model::{
    KnowledgeFrontMatter, KnowledgeRevision, KnowledgeSpace, KnowledgeVariant,
    KnowledgeVariantWrite, PropertySchema, PropertyValues, content_hash,
};
use crate::properties::check_variant;

/// A conditional save: the variant written, or the revision it is really at.
#[derive(Debug, Clone, PartialEq)]
pub enum VariantSave {
    Saved(Box<KnowledgeVariant>),
    Conflict { expected: i32, current: i32 },
}

impl KnowledgeRepository {
    pub async fn write_variant(
        &self,
        document: &KnowledgeDocumentId,
        lang: &str,
        content: &KnowledgeVariantWrite,
        author: &UserId,
    ) -> Result<KnowledgeVariant, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let space = lock_document_space(&mut tx, document).await?;
        let target = Target {
            space: &space,
            document,
            lang,
        };
        let variant = write_locked(&mut tx, &target, content, author).await?;
        tx.commit().await?;
        Ok(variant)
    }

    pub async fn save_variant(
        &self,
        document: &KnowledgeDocumentId,
        lang: &str,
        save: &KnowledgeSave,
        author: &UserId,
    ) -> Result<VariantSave, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let space = lock_document_space(&mut tx, document).await?;
        if let Some(expected) = save.expected_revision {
            let current = sqlx::query_scalar!(
                "SELECT revision FROM knowledge_variants WHERE document_id = $1 AND lang = $2",
                document as _,
                lang
            )
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(0);
            if current != expected {
                return Ok(VariantSave::Conflict { expected, current });
            }
        }
        let target = Target {
            space: &space,
            document,
            lang,
        };
        let variant = write_locked(&mut tx, &target, &save.variant, author).await?;
        tx.commit().await?;
        Ok(VariantSave::Saved(Box::new(variant)))
    }

    pub async fn find_variant(
        &self,
        document: &KnowledgeDocumentId,
        lang: &str,
    ) -> Result<Option<KnowledgeVariant>, KnowledgeError> {
        Ok(sqlx::query_as!(
            VariantRow,
            r#"SELECT document_id AS "document_id: KnowledgeDocumentId", lang, title, description, body, front_matter AS "front_matter: Json<KnowledgeFrontMatter>", properties AS "properties: Json<PropertyValues>", content_hash AS "content_hash: ContentHash", revision, updated_by AS "updated_by: UserId", created_at, updated_at FROM knowledge_variants WHERE document_id = $1 AND lang = $2"#,
            document as _,
            lang
        )
        .fetch_optional(&*self.read)
        .await?
        .map(KnowledgeVariant::from))
    }

    pub async fn list_variants(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Vec<KnowledgeVariant>, KnowledgeError> {
        Ok(sqlx::query_as!(
            VariantRow,
            r#"SELECT document_id AS "document_id: KnowledgeDocumentId", lang, title, description, body, front_matter AS "front_matter: Json<KnowledgeFrontMatter>", properties AS "properties: Json<PropertyValues>", content_hash AS "content_hash: ContentHash", revision, updated_by AS "updated_by: UserId", created_at, updated_at FROM knowledge_variants WHERE document_id = $1 ORDER BY lang"#,
            document as _
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeVariant::from)
        .collect())
    }

    pub async fn list_space_variants(
        &self,
        space: &KnowledgeSpaceId,
        lang: &str,
    ) -> Result<Vec<KnowledgeVariant>, KnowledgeError> {
        Ok(sqlx::query_as!(
            VariantRow,
            r#"SELECT v.document_id AS "document_id: KnowledgeDocumentId", v.lang, v.title, v.description,
                      v.body, v.front_matter AS "front_matter: Json<KnowledgeFrontMatter>",
                      v.properties AS "properties: Json<PropertyValues>",
                      v.content_hash AS "content_hash: ContentHash", v.revision,
                      v.updated_by AS "updated_by: UserId", v.created_at, v.updated_at
                 FROM knowledge_variants v
                 JOIN knowledge_documents d ON d.id = v.document_id
                WHERE d.space_id = $1 AND v.lang = $2 AND d.trashed_at IS NULL
                ORDER BY v.document_id"#,
            space as _,
            lang
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeVariant::from)
        .collect())
    }

    pub async fn list_revisions(
        &self,
        document: &KnowledgeDocumentId,
        lang: &str,
    ) -> Result<Vec<KnowledgeRevision>, KnowledgeError> {
        Ok(sqlx::query_as!(
            RevisionRow,
            r#"SELECT document_id AS "document_id: KnowledgeDocumentId", lang, revision, title, description, body, front_matter AS "front_matter: Json<KnowledgeFrontMatter>", properties AS "properties: Json<PropertyValues>", content_hash AS "content_hash: ContentHash", author_id AS "author_id: UserId", created_at
                 FROM knowledge_revisions WHERE document_id = $1 AND lang = $2
                ORDER BY revision"#,
            document as _,
            lang
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeRevision::from)
        .collect())
    }

    pub async fn find_revision(
        &self,
        document: &KnowledgeDocumentId,
        lang: &str,
        number: i32,
    ) -> Result<Option<KnowledgeRevision>, KnowledgeError> {
        Ok(sqlx::query_as!(
            RevisionRow,
            r#"SELECT document_id AS "document_id: KnowledgeDocumentId", lang, revision, title, description, body, front_matter AS "front_matter: Json<KnowledgeFrontMatter>", properties AS "properties: Json<PropertyValues>", content_hash AS "content_hash: ContentHash", author_id AS "author_id: UserId", created_at
                 FROM knowledge_revisions WHERE document_id = $1 AND lang = $2 AND revision = $3"#,
            document as _,
            lang,
            number
        )
        .fetch_optional(&*self.read)
        .await?
        .map(KnowledgeRevision::from))
    }

    pub async fn delete_variant(
        &self,
        document: &KnowledgeDocumentId,
        lang: &str,
    ) -> Result<bool, KnowledgeError> {
        let removed = sqlx::query!(
            "DELETE FROM knowledge_variants WHERE document_id = $1 AND lang = $2",
            document as _,
            lang
        )
        .execute(&*self.write)
        .await?
        .rows_affected();
        Ok(removed > 0)
    }
}

async fn lock_document_space(
    conn: &mut PgConnection,
    document: &KnowledgeDocumentId,
) -> Result<KnowledgeSpace, KnowledgeError> {
    let space_row = sqlx::query_as!(
        SpaceRow,
        r#"SELECT s.id AS "id: KnowledgeSpaceId", s.slug, s.name, s.default_lang, s.langs, s.property_schema AS "property_schema: Json<PropertySchema>", s.created_by AS "created_by: UserId", s.created_at, s.updated_at
             FROM knowledge_documents d
             JOIN knowledge_spaces s ON s.id = d.space_id
            WHERE d.id = $1 AND d.trashed_at IS NULL
              FOR UPDATE OF d"#,
        document as _
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| KnowledgeError::DocumentNotFound(document.clone()))?;
    Ok(KnowledgeSpace::from(space_row))
}

struct Target<'a> {
    space: &'a KnowledgeSpace,
    document: &'a KnowledgeDocumentId,
    lang: &'a str,
}

async fn write_locked(
    conn: &mut PgConnection,
    target: &Target<'_>,
    content: &KnowledgeVariantWrite,
    author: &UserId,
) -> Result<KnowledgeVariant, KnowledgeError> {
    let Target {
        space,
        document,
        lang,
    } = *target;
    check_variant(space, lang, content)?;
    let hash = content_hash(&content.title, &content.description, &content.body);
    let row = sqlx::query_as!(
        VariantRow,
        r#"INSERT INTO knowledge_variants
                  (document_id, lang, title, description, body, front_matter, properties, content_hash,
                   updated_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
           ON CONFLICT (document_id, lang) DO UPDATE SET
                  title = EXCLUDED.title,
                  description = EXCLUDED.description,
                  body = EXCLUDED.body,
                  front_matter = EXCLUDED.front_matter,
                  properties = EXCLUDED.properties,
                  content_hash = EXCLUDED.content_hash,
                  updated_by = EXCLUDED.updated_by,
                  revision = knowledge_variants.revision + 1,
                  updated_at = CURRENT_TIMESTAMP
           RETURNING document_id AS "document_id: KnowledgeDocumentId", lang, title, description, body, front_matter AS "front_matter: Json<KnowledgeFrontMatter>", properties AS "properties: Json<PropertyValues>", content_hash AS "content_hash: ContentHash", revision, updated_by AS "updated_by: UserId", created_at, updated_at"#,
        document as _,
        lang,
        content.title,
        content.description,
        content.body,
        Json(&content.front_matter) as _,
        Json(&content.properties) as _,
        &hash as _,
        author as _
    )
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO knowledge_revisions
                (document_id, lang, revision, title, description, body, front_matter, properties,
                 content_hash, author_id)
         SELECT document_id, lang, revision, title, description, body, front_matter, properties,
                content_hash, $3
           FROM knowledge_variants
          WHERE document_id = $1 AND lang = $2",
        document as _,
        lang,
        author as _
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO knowledge_index_jobs (document_id, lang, content_hash)
         VALUES ($1, $2, $3)
         ON CONFLICT (document_id, lang, content_hash) DO UPDATE SET
                state = 'pending', attempts = 0, last_error = NULL, updated_at = CURRENT_TIMESTAMP
          WHERE knowledge_index_jobs.state <> 'pending'",
        document as _,
        lang,
        &hash as _
    )
    .execute(&mut *conn)
    .await?;
    Ok(KnowledgeVariant::from(row))
}
