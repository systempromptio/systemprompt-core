//! The grant routes: a space's or a document's access panel, replacing its
//! own grants, and a document's inheritance switch. Each answers the panel
//! after the change.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::Path;
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_models::knowledge::exchange::KnowledgeTarget;
use systemprompt_models::knowledge::{
    KnowledgeAccessPanel, KnowledgeGrantChange, KnowledgeInheritChange,
};

use super::{KnowledgeHttpError, OpenKnowledge};
use crate::backend::KnowledgeFailure;

fn checked(grants: &[KnowledgeGrantChange]) -> Result<(), KnowledgeHttpError> {
    grants
        .iter()
        .try_for_each(|grant| grant.subject.check())
        .map_err(|error| KnowledgeFailure::from(error).into())
}

async fn panel(
    open: &OpenKnowledge,
    target: KnowledgeTarget,
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    Ok(Json(open.backend.access(&open.caller, &target).await?))
}

async fn replace(
    open: &OpenKnowledge,
    target: KnowledgeTarget,
    grants: &[KnowledgeGrantChange],
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    checked(grants)?;
    let panel = open
        .backend
        .set_grants(&open.caller, &target, grants)
        .await?;
    Ok(Json(panel))
}

pub async fn space_access(
    open: OpenKnowledge,
    Path(space): Path<KnowledgeSpaceId>,
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    panel(&open, KnowledgeTarget::Space(space)).await
}

pub async fn set_space_access(
    open: OpenKnowledge,
    Path(space): Path<KnowledgeSpaceId>,
    Json(grants): Json<Vec<KnowledgeGrantChange>>,
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    replace(&open, KnowledgeTarget::Space(space), &grants).await
}

pub async fn document_access(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    panel(&open, KnowledgeTarget::Document(document)).await
}

pub async fn set_document_access(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
    Json(grants): Json<Vec<KnowledgeGrantChange>>,
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    replace(&open, KnowledgeTarget::Document(document), &grants).await
}

pub async fn set_inherit(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
    Json(change): Json<KnowledgeInheritChange>,
) -> Result<Json<KnowledgeAccessPanel>, KnowledgeHttpError> {
    let panel = open
        .backend
        .set_inherit(&open.caller, &document, change)
        .await?;
    Ok(Json(panel))
}
