//! The reading routes: the tree, a document, its variants and revisions,
//! search, answers and the people a grant can name.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::{Path, Query};
use systemprompt_identifiers::KnowledgeDocumentId;
use systemprompt_models::knowledge::KnowledgeRevision;
use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeDocumentRead, KnowledgePerson, KnowledgeQuestion,
    KnowledgeSearchQuery, KnowledgeSearchResults, KnowledgeTree, KnowledgeVariantSummary,
};

use super::params::{LangParams, PeopleParams};
use super::{KnowledgeHttpError, OpenKnowledge};

pub async fn tree(
    open: OpenKnowledge,
    Query(params): Query<LangParams>,
) -> Result<Json<KnowledgeTree>, KnowledgeHttpError> {
    let tree = open
        .backend
        .tree(&open.caller, params.lang.as_deref())
        .await?;
    Ok(Json(tree))
}

pub async fn document(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
    Query(params): Query<LangParams>,
) -> Result<Json<KnowledgeDocumentRead>, KnowledgeHttpError> {
    let read = open
        .backend
        .read_document(&open.caller, &document, params.lang.as_deref())
        .await?;
    Ok(Json(read))
}

pub async fn variants(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
) -> Result<Json<Vec<KnowledgeVariantSummary>>, KnowledgeHttpError> {
    Ok(Json(
        open.backend.list_variants(&open.caller, &document).await?,
    ))
}

pub async fn revisions(
    open: OpenKnowledge,
    Path((document, lang)): Path<(KnowledgeDocumentId, String)>,
) -> Result<Json<Vec<KnowledgeRevision>>, KnowledgeHttpError> {
    let revisions = open
        .backend
        .list_revisions(&open.caller, &document, &lang)
        .await?;
    Ok(Json(revisions))
}

pub async fn search(
    open: OpenKnowledge,
    Json(query): Json<KnowledgeSearchQuery>,
) -> Result<Json<KnowledgeSearchResults>, KnowledgeHttpError> {
    Ok(Json(open.backend.search(&open.caller, &query).await?))
}

pub async fn answer(
    open: OpenKnowledge,
    Json(question): Json<KnowledgeQuestion>,
) -> Result<Json<KnowledgeAnswer>, KnowledgeHttpError> {
    Ok(Json(open.backend.answer(&open.caller, &question).await?))
}

pub async fn people(
    open: OpenKnowledge,
    Query(params): Query<PeopleParams>,
) -> Result<Json<Vec<KnowledgePerson>>, KnowledgeHttpError> {
    let people = open
        .backend
        .people(&open.caller, &params.query, params.limit)
        .await?;
    Ok(Json(people))
}
