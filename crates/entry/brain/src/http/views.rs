//! The read views: the overview, the declared kinds and topics, ranked
//! search, recall receipts, the subject graph and disputes. Each calls one
//! read of the brain service, which applies the caller's visibility.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query};
use axum::{Extension, Json};
use systemprompt_brain::service::{GraphQuery, TextQuery};
use systemprompt_identifiers::{BrainRecallId, FactKindId, TopicId};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::brain::views::{
    BrainGraph, BrainOverview, DisputePage, KindView, RecallDetail, RecallPage, SearchResults,
    TopicView,
};
use systemprompt_models::brain::{FactStatus, SubjectKey};

use super::facts::limit;
use super::read_params::{DisputeParams, GraphParams, RecallParams, TextSearchParams};
use super::{BrainHttpError, OpenBrain};

const SEARCH_DEFAULT: u32 = 20;
const SEARCH_MAX: u32 = 100;
const GRAPH_DEFAULT: u32 = 200;
const GRAPH_MAX: u32 = 500;
const MAX_DEPTH: u8 = 2;

fn invalid(message: &str) -> BrainHttpError {
    ApiError::validation_error(message, Vec::new())
        .with_error_key("invalid_params")
        .into()
}

pub(super) async fn overview(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
) -> Result<Json<BrainOverview>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    Ok(Json(service.overview(&caller).await?))
}

pub(super) async fn kinds(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
) -> Result<Json<Vec<KindView>>, BrainHttpError> {
    let (service, _caller) = state.open(&req_ctx)?;
    Ok(Json(service.kinds().await?))
}

pub(super) async fn topics(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
) -> Result<Json<Vec<TopicView>>, BrainHttpError> {
    let (service, _caller) = state.open(&req_ctx)?;
    Ok(Json(service.topics().await?))
}

pub(super) async fn search(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<TextSearchParams>,
) -> Result<Json<SearchResults>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let q = params.q.unwrap_or_default();
    if q.trim().is_empty() {
        return Err(ApiError::bad_request("the search needs a non-empty q")
            .with_error_key("empty_query")
            .into());
    }
    let kind = params.kind.map(FactKindId::try_new).transpose()?;
    let statuses = match params.status {
        Some(status) => status
            .split(',')
            .map(|s| s.trim().parse::<FactStatus>())
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let limit = params.limit.unwrap_or(SEARCH_DEFAULT).clamp(1, SEARCH_MAX);
    let query = TextQuery {
        q,
        kind,
        statuses,
        limit: usize::try_from(limit).unwrap_or(1),
    };
    let caller = caller.with_project(params.project);
    Ok(Json(service.text_search(&caller, &query).await?))
}

pub(super) async fn recalls(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<RecallParams>,
) -> Result<Json<RecallPage>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let mine = params.mine.unwrap_or(true);
    let page = service
        .recalls(&caller, mine, params.after.as_deref(), limit(params.limit))
        .await?;
    Ok(Json(page))
}

pub(super) async fn recall(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<BrainRecallId>,
) -> Result<Json<RecallDetail>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    service
        .recall(&caller, &id)
        .await?
        .map(Json)
        .ok_or_else(|| {
            ApiError::not_found(format!("recall {id} not found"))
                .with_error_key("recall_not_found")
                .into()
        })
}

pub(super) async fn graph(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<GraphParams>,
) -> Result<Json<BrainGraph>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let depth = params.depth.unwrap_or(1);
    if !(1..=MAX_DEPTH).contains(&depth) {
        return Err(invalid("depth must be 1 or 2"));
    }
    let limit = params.limit.unwrap_or(GRAPH_DEFAULT).clamp(1, GRAPH_MAX);
    let query = GraphQuery {
        subject: params
            .subject
            .map(|subject| subject.parse::<SubjectKey>())
            .transpose()?,
        kind: params.kind.map(FactKindId::try_new).transpose()?,
        topic: params.topic.map(TopicId::try_new).transpose()?,
        depth,
        limit: usize::try_from(limit).unwrap_or(1),
    };
    let caller = caller.with_project(params.project);
    Ok(Json(service.graph(&caller, &query).await?))
}

pub(super) async fn disputes(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<DisputeParams>,
) -> Result<Json<DisputePage>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let caller = caller.with_project(params.project);
    let page = service
        .disputes(
            &caller,
            params.status,
            params.after.as_deref(),
            limit(params.limit),
        )
        .await?;
    Ok(Json(page))
}
