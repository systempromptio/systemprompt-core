//! What a caller may do: the level they hold on a document or a space, the
//! documents they may read, and the access panel of a target.
//!
//! A document's level is read from the closure alone, as retrieval reads
//! it: a caller reaches a document through a row for them, for one of their
//! roles or for one of their groups.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};

use super::KnowledgeRepository;
use super::closure::{find_space_owner, list_space_grants, list_tree};
use super::rows::level;
use crate::access::{self, KnowledgeCaller, space_level};
use crate::error::KnowledgeError;
use crate::model::{KnowledgeAccessPanel, KnowledgeLevel};

impl KnowledgeRepository {
    pub async fn find_document_level(
        &self,
        document: &KnowledgeDocumentId,
        caller: &KnowledgeCaller,
    ) -> Result<Option<KnowledgeLevel>, KnowledgeError> {
        let stored = sqlx::query_scalar!(
            r#"SELECT MAX(level) AS "level"
                 FROM knowledge_access
                WHERE document_id = $1
                  AND ((subject_kind = 'user' AND subject_id = $2)
                       OR (subject_kind = 'role' AND subject_id = ANY($3::text[]))
                       OR (subject_kind = 'group' AND subject_id = ANY($4::text[])))"#,
            document as _,
            caller.user as _,
            caller.roles.as_slice(),
            caller.groups.as_slice()
        )
        .fetch_one(&*self.read)
        .await?;
        stored.map(level).transpose()
    }

    pub async fn find_space_level(
        &self,
        space: &KnowledgeSpaceId,
        caller: &KnowledgeCaller,
    ) -> Result<Option<KnowledgeLevel>, KnowledgeError> {
        let mut tx = self.read.begin().await?;
        let owner = find_space_owner(&mut tx, space).await?;
        let grants = list_space_grants(&mut tx, space).await?;
        tx.commit().await?;
        Ok(space_level(caller, owner.as_ref(), &grants))
    }

    pub async fn list_readable_documents(
        &self,
        space: &KnowledgeSpaceId,
        caller: &KnowledgeCaller,
    ) -> Result<Vec<KnowledgeDocumentId>, KnowledgeError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT DISTINCT d.id AS "id!: KnowledgeDocumentId"
                 FROM knowledge_documents d
                 JOIN knowledge_access x ON x.document_id = d.id
                WHERE d.space_id = $1 AND d.trashed_at IS NULL
                  AND ((x.subject_kind = 'user' AND x.subject_id = $2)
                       OR (x.subject_kind = 'role' AND x.subject_id = ANY($3::text[]))
                       OR (x.subject_kind = 'group' AND x.subject_id = ANY($4::text[])))"#,
            space as _,
            caller.user as _,
            caller.roles.as_slice(),
            caller.groups.as_slice()
        )
        .fetch_all(&*self.read)
        .await?)
    }

    pub async fn get_access_panel(
        &self,
        space: &KnowledgeSpaceId,
        document: Option<&KnowledgeDocumentId>,
        caller: &KnowledgeCaller,
    ) -> Result<KnowledgeAccessPanel, KnowledgeError> {
        let mut tx = self.read.begin().await?;
        let owner = find_space_owner(&mut tx, space).await?;
        let nodes = list_tree(&mut tx, space).await?;
        let grants = list_space_grants(&mut tx, space).await?;
        tx.commit().await?;
        let own = grants
            .iter()
            .filter(|grant| grant.document.as_ref() == document)
            .cloned()
            .collect();
        let Some(document) = document else {
            return Ok(KnowledgeAccessPanel {
                space: space.clone(),
                document: None,
                inherit_access: false,
                own,
                inherited: Vec::new(),
                effective: Vec::new(),
                caller_level: space_level(caller, owner.as_ref(), &grants),
            });
        };
        let node = nodes
            .iter()
            .find(|node| &node.id == document)
            .ok_or_else(|| KnowledgeError::DocumentNotFound(document.clone()))?;
        let effective: Vec<_> = access::closure(&nodes, &grants, owner.as_ref())
            .into_iter()
            .filter(|entry| &entry.document == document)
            .collect();
        Ok(KnowledgeAccessPanel {
            space: space.clone(),
            document: Some(document.clone()),
            inherit_access: node.inherit_access,
            own,
            inherited: access::inherited(&nodes, &grants, document),
            caller_level: caller.level_in(&effective),
            effective,
        })
    }
}
