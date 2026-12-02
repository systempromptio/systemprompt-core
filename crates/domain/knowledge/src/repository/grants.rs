//! Grants, inheritance switches and the access panel.
//!
//! Writing or revoking a grant rewrites the access closure of its target
//! (the whole space for a space grant, the document and its subtree
//! otherwise) in the same transaction, and so does turning a document's
//! inheritance on or off. Turning it off with `copy_inherited` first writes
//! what the document inherited as its own grants (an own grant for the same
//! subject is kept), so its access stays the same.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeGrantId, KnowledgeSpaceId, UserId};

use super::KnowledgeRepository;
use super::closure::{list_space_grants, list_tree, lock_space, rewrite_access, space_of};
use super::rows::{AccessRow, DocumentRow, GrantRow};
use crate::access;
use crate::error::KnowledgeError;
use crate::model::{
    KnowledgeAccessEntry, KnowledgeDocument, KnowledgeGrant, KnowledgeInheritChange,
    KnowledgeSubject,
};

impl KnowledgeRepository {
    pub async fn set_grant(
        &self,
        grant: &KnowledgeGrant,
        granted_by: &UserId,
    ) -> Result<(), KnowledgeError> {
        grant.subject.check()?;
        let mut tx = self.write.begin().await?;
        if let Some(document) = &grant.document
            && space_of(&mut tx, document).await? != grant.space
        {
            return Err(KnowledgeError::MoveAcrossSpaces(document.clone()));
        }
        let owner = lock_space(&mut tx, &grant.space).await?;
        let id = KnowledgeGrantId::generate();
        sqlx::query!(
            "INSERT INTO knowledge_grants (id, space_id, document_id, subject_kind, subject_id, level, granted_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (space_id, document_id, subject_kind, subject_id) DO UPDATE SET
                    level = EXCLUDED.level,
                    granted_by = EXCLUDED.granted_by,
                    updated_at = CURRENT_TIMESTAMP",
            id as _,
            grant.space as _,
            grant.document.as_ref() as _,
            grant.subject.kind.as_db(),
            grant.subject.id,
            grant.level.as_db(),
            granted_by as _
        )
        .execute(&mut *tx)
        .await?;
        rewrite_access(
            &mut tx,
            &grant.space,
            owner.as_ref(),
            grant.document.as_ref(),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_grant(
        &self,
        space: &KnowledgeSpaceId,
        document: Option<&KnowledgeDocumentId>,
        subject: &KnowledgeSubject,
    ) -> Result<bool, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let owner = lock_space(&mut tx, space).await?;
        let removed = sqlx::query!(
            "DELETE FROM knowledge_grants
              WHERE space_id = $1 AND document_id IS NOT DISTINCT FROM $2
                AND subject_kind = $3 AND subject_id = $4",
            space as _,
            document as _,
            subject.kind.as_db(),
            subject.id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        rewrite_access(&mut tx, space, owner.as_ref(), document).await?;
        tx.commit().await?;
        Ok(removed > 0)
    }

    pub async fn list_grants(
        &self,
        space: &KnowledgeSpaceId,
        document: Option<&KnowledgeDocumentId>,
    ) -> Result<Vec<KnowledgeGrant>, KnowledgeError> {
        sqlx::query_as!(
            GrantRow,
            r#"SELECT space_id AS "space_id: KnowledgeSpaceId", document_id AS "document_id: KnowledgeDocumentId", subject_kind, subject_id, level
                 FROM knowledge_grants
                WHERE space_id = $1 AND document_id IS NOT DISTINCT FROM $2
                ORDER BY subject_kind, subject_id"#,
            space as _,
            document as _,
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeGrant::try_from)
        .collect()
    }

    pub async fn list_all_grants(
        &self,
        space: &KnowledgeSpaceId,
    ) -> Result<Vec<KnowledgeGrant>, KnowledgeError> {
        let mut conn = self.read.acquire().await?;
        list_space_grants(&mut conn, space).await
    }

    pub async fn set_inherit(
        &self,
        document: &KnowledgeDocumentId,
        change: KnowledgeInheritChange,
        changed_by: &UserId,
    ) -> Result<KnowledgeDocument, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let space = space_of(&mut tx, document).await?;
        let owner = lock_space(&mut tx, &space).await?;
        if !change.inherit && change.copy_inherited {
            let nodes = list_tree(&mut tx, &space).await?;
            let grants = list_space_grants(&mut tx, &space).await?;
            let copied = access::inherited(&nodes, &grants, document);
            let ids: Vec<String> = copied
                .iter()
                .map(|_| KnowledgeGrantId::generate().as_str().to_owned())
                .collect();
            let kinds: Vec<String> = copied
                .iter()
                .map(|held| held.subject.kind.as_db().to_owned())
                .collect();
            let subjects: Vec<String> = copied.iter().map(|held| held.subject.id.clone()).collect();
            let levels: Vec<i16> = copied.iter().map(|held| held.level.as_db()).collect();
            sqlx::query!(
                "INSERT INTO knowledge_grants (id, space_id, document_id, subject_kind, subject_id, level, granted_by)
                 SELECT copied.id, $1::text, $2::text, copied.kind, copied.subject, copied.level, $7::text
                   FROM UNNEST($3::text[], $4::text[], $5::text[], $6::int2[])
                        AS copied(id, kind, subject, level)
                 ON CONFLICT (space_id, document_id, subject_kind, subject_id) DO NOTHING",
                space as _,
                document as _,
                ids.as_slice(),
                kinds.as_slice(),
                subjects.as_slice(),
                levels.as_slice(),
                changed_by as _
            )
            .execute(&mut *tx)
            .await?;
        }
        let row = sqlx::query_as!(
            DocumentRow,
            r#"UPDATE knowledge_documents SET inherit_access = $2, updated_at = CURRENT_TIMESTAMP
                WHERE id = $1
               RETURNING id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at"#,
            document as _,
            change.inherit
        )
        .fetch_one(&mut *tx)
        .await?;
        let updated = KnowledgeDocument::try_from(row)?;
        rewrite_access(&mut tx, &space, owner.as_ref(), Some(document)).await?;
        tx.commit().await?;
        Ok(updated)
    }

    pub async fn list_access(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Vec<KnowledgeAccessEntry>, KnowledgeError> {
        sqlx::query_as!(
            AccessRow,
            r#"SELECT document_id AS "document_id: KnowledgeDocumentId", subject_kind, subject_id, level
                 FROM knowledge_access WHERE document_id = $1
                ORDER BY subject_kind, subject_id"#,
            document as _
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeAccessEntry::try_from)
        .collect()
    }
}
