//! The writing routes: spaces, documents, variant saves, moves, trash and
//! restore. A save names the revision it was edited from and is refused with
//! 409 `revision_conflict` when the variant moved on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_models::knowledge::exchange::{
    KnowledgeCreate, KnowledgeDocumentRead, KnowledgeSave,
};
use systemprompt_models::knowledge::{
    KnowledgeDocument, KnowledgeDocumentMove, KnowledgeSpace, KnowledgeSpaceEdit, KnowledgeVariant,
    NewKnowledgeSpace,
};

use super::{KnowledgeHttpError, OpenKnowledge};
use crate::backend::KnowledgeFailure;

pub async fn create_space(
    open: OpenKnowledge,
    Json(space): Json<NewKnowledgeSpace>,
) -> Result<(StatusCode, Json<KnowledgeSpace>), KnowledgeHttpError> {
    space.check().map_err(KnowledgeFailure::from)?;
    let created = open.backend.create_space(&open.caller, &space).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn edit_space(
    open: OpenKnowledge,
    Path(space): Path<KnowledgeSpaceId>,
    Json(edit): Json<KnowledgeSpaceEdit>,
) -> Result<Json<KnowledgeSpace>, KnowledgeHttpError> {
    Ok(Json(
        open.backend.edit_space(&open.caller, &space, &edit).await?,
    ))
}

pub async fn create_document(
    open: OpenKnowledge,
    Json(create): Json<KnowledgeCreate>,
) -> Result<(StatusCode, Json<KnowledgeDocumentRead>), KnowledgeHttpError> {
    create.variant.check().map_err(KnowledgeFailure::from)?;
    let created = open.backend.create_document(&open.caller, &create).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn save_variant(
    open: OpenKnowledge,
    Path((document, lang)): Path<(KnowledgeDocumentId, String)>,
    Json(save): Json<KnowledgeSave>,
) -> Result<Json<KnowledgeVariant>, KnowledgeHttpError> {
    save.variant.check().map_err(KnowledgeFailure::from)?;
    let saved = open
        .backend
        .save_variant(&open.caller, &document, &lang, &save)
        .await?;
    Ok(Json(saved))
}

pub async fn move_document(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
    Json(to): Json<KnowledgeDocumentMove>,
) -> Result<Json<KnowledgeDocument>, KnowledgeHttpError> {
    if to.parent.as_ref() == Some(&document) {
        return Err(KnowledgeFailure::InvalidMove.into());
    }
    Ok(Json(
        open.backend
            .move_document(&open.caller, &document, &to)
            .await?,
    ))
}

pub async fn trash(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
) -> Result<Json<KnowledgeDocument>, KnowledgeHttpError> {
    Ok(Json(
        open.backend.trash_document(&open.caller, &document).await?,
    ))
}

pub async fn restore(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
) -> Result<Json<KnowledgeDocument>, KnowledgeHttpError> {
    Ok(Json(
        open.backend
            .restore_document(&open.caller, &document)
            .await?,
    ))
}
