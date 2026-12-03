//! What a reader reaches across every space, and the titles of the tree.
//!
//! [`KnowledgeRepository::list_readable`] reads the access closure for the
//! caller, their roles and their groups and gives each live document they
//! reach with the highest level any of those rows grants;
//! [`KnowledgeRepository::list_variant_titles`] gives every language and title
//! of a space's live documents, so the tree is titled without reading bodies.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};

use super::KnowledgeRepository;
use super::rows::level;
use crate::access::KnowledgeCaller;
use crate::error::KnowledgeError;
use crate::model::KnowledgeLevel;

/// A live document the caller reaches, and the level they hold on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadableDocument {
    pub space: KnowledgeSpaceId,
    pub document: KnowledgeDocumentId,
    pub level: KnowledgeLevel,
}

/// One language of a document and its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantTitle {
    pub document: KnowledgeDocumentId,
    pub lang: String,
    pub title: String,
}

impl KnowledgeRepository {
    pub async fn list_readable(
        &self,
        caller: &KnowledgeCaller,
    ) -> Result<Vec<ReadableDocument>, KnowledgeError> {
        let rows = sqlx::query!(
            r#"SELECT d.space_id AS "space_id: KnowledgeSpaceId",
                      d.id AS "document_id: KnowledgeDocumentId",
                      MAX(x.level) AS "level!"
                 FROM knowledge_documents d
                 JOIN knowledge_access x ON x.document_id = d.id
                WHERE d.trashed_at IS NULL
                  AND ((x.subject_kind = 'user' AND x.subject_id = $1)
                       OR (x.subject_kind = 'role' AND x.subject_id = ANY($2::text[]))
                       OR (x.subject_kind = 'group' AND x.subject_id = ANY($3::text[])))
                GROUP BY d.space_id, d.id
                ORDER BY d.space_id, d.id"#,
            caller.user as _,
            caller.roles.as_slice(),
            caller.groups.as_slice()
        )
        .fetch_all(&*self.read)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(ReadableDocument {
                    space: row.space_id,
                    document: row.document_id,
                    level: level(row.level)?,
                })
            })
            .collect()
    }

    pub async fn list_variant_titles(
        &self,
        space: &KnowledgeSpaceId,
    ) -> Result<Vec<VariantTitle>, KnowledgeError> {
        Ok(sqlx::query_as!(
            VariantTitle,
            r#"SELECT v.document_id AS "document: KnowledgeDocumentId", v.lang, v.title
                 FROM knowledge_variants v
                 JOIN knowledge_documents d ON d.id = v.document_id
                WHERE d.space_id = $1 AND d.trashed_at IS NULL
                ORDER BY v.document_id, v.lang"#,
            space as _
        )
        .fetch_all(&*self.read)
        .await?)
    }
}
