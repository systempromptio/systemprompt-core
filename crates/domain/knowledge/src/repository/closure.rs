//! The space lock, the tree and grant reads, and the closure rewrite every
//! tree or grant write runs before it commits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use sqlx::PgConnection;
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId, UserId};

use super::rows::{GrantRow, NodeRow};
use crate::access;
use crate::error::KnowledgeError;
use crate::model::{KnowledgeGrant, KnowledgeTreeNode};

pub(super) async fn lock_space(
    conn: &mut PgConnection,
    space: &KnowledgeSpaceId,
) -> Result<Option<UserId>, KnowledgeError> {
    let row = sqlx::query!(
        r#"SELECT created_by AS "created_by: UserId" FROM knowledge_spaces WHERE id = $1 FOR UPDATE"#,
        space as _
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| KnowledgeError::SpaceNotFound(space.clone()))?;
    Ok(row.created_by)
}

pub(super) async fn find_space_owner(
    conn: &mut PgConnection,
    space: &KnowledgeSpaceId,
) -> Result<Option<UserId>, KnowledgeError> {
    let row = sqlx::query!(
        r#"SELECT created_by AS "created_by: UserId" FROM knowledge_spaces WHERE id = $1"#,
        space as _
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| KnowledgeError::SpaceNotFound(space.clone()))?;
    Ok(row.created_by)
}

pub(super) async fn list_tree(
    conn: &mut PgConnection,
    space: &KnowledgeSpaceId,
) -> Result<Vec<KnowledgeTreeNode>, KnowledgeError> {
    let rows = sqlx::query_as!(
        NodeRow,
        r#"SELECT id AS "id: KnowledgeDocumentId", parent_id AS "parent_id: KnowledgeDocumentId",
                  inherit_access
             FROM knowledge_documents WHERE space_id = $1"#,
        space as _
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(KnowledgeTreeNode::from).collect())
}

pub(super) async fn list_space_grants(
    conn: &mut PgConnection,
    space: &KnowledgeSpaceId,
) -> Result<Vec<KnowledgeGrant>, KnowledgeError> {
    let rows = sqlx::query_as!(
        GrantRow,
        r#"SELECT space_id AS "space_id: KnowledgeSpaceId",
                  document_id AS "document_id: KnowledgeDocumentId",
                  subject_kind, subject_id, level
             FROM knowledge_grants WHERE space_id = $1"#,
        space as _
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter().map(KnowledgeGrant::try_from).collect()
}

pub(super) async fn rewrite_access(
    conn: &mut PgConnection,
    space: &KnowledgeSpaceId,
    owner: Option<&UserId>,
    root: Option<&KnowledgeDocumentId>,
) -> Result<(), KnowledgeError> {
    let nodes = list_tree(conn, space).await?;
    let grants = list_space_grants(conn, space).await?;
    let scope: Vec<KnowledgeDocumentId> = root.map_or_else(
        || nodes.iter().map(|node| node.id.clone()).collect(),
        |root| access::subtree(&nodes, root),
    );
    let in_scope: HashSet<&KnowledgeDocumentId> = scope.iter().collect();
    let entries: Vec<_> = access::closure(&nodes, &grants, owner)
        .into_iter()
        .filter(|entry| in_scope.contains(&entry.document))
        .collect();
    let scope_ids: Vec<String> = scope.iter().map(|id| id.as_str().to_owned()).collect();
    let documents: Vec<String> = entries
        .iter()
        .map(|entry| entry.document.as_str().to_owned())
        .collect();
    let kinds: Vec<String> = entries
        .iter()
        .map(|entry| entry.subject.kind.as_db().to_owned())
        .collect();
    let subjects: Vec<String> = entries
        .iter()
        .map(|entry| entry.subject.id.clone())
        .collect();
    let levels: Vec<i16> = entries.iter().map(|entry| entry.level.as_db()).collect();
    sqlx::query!(
        "DELETE FROM knowledge_access WHERE document_id = ANY($1::text[])",
        scope_ids.as_slice()
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO knowledge_access (document_id, subject_kind, subject_id, level)
         SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::int2[])",
        documents.as_slice(),
        kinds.as_slice(),
        subjects.as_slice(),
        levels.as_slice()
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(super) async fn space_of(
    conn: &mut PgConnection,
    document: &KnowledgeDocumentId,
) -> Result<KnowledgeSpaceId, KnowledgeError> {
    sqlx::query_scalar!(
        r#"SELECT space_id AS "space_id: KnowledgeSpaceId" FROM knowledge_documents WHERE id = $1"#,
        document as _
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| KnowledgeError::DocumentNotFound(document.clone()))
}
