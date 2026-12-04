//! Fact reads, search, the subject view and person-entered facts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::Utc;
use systemprompt_brain::FactFilter;
use systemprompt_brain::service::FactWhy;
use systemprompt_identifiers::{BrainFactId, FactKindId};
use systemprompt_models::RequestContext;
use systemprompt_models::brain::views::{FactView, FactViewPage};
use systemprompt_models::brain::{EnteredFact, FactRevision, FactStatus, RecallCtx, SubjectKey};

use super::dto::{EnterAccepted, PageParams, ProjectParams, SearchParams, WhyParams};
use super::{BrainHttpError, OpenBrain};

const MAX_LIMIT: u32 = 500;

pub(super) fn limit(requested: Option<u32>) -> i64 {
    requested.map_or(FactFilter::DEFAULT_LIMIT, |n| {
        i64::from(n.clamp(1, MAX_LIMIT))
    })
}

fn filter(params: SearchParams) -> Result<FactFilter, BrainHttpError> {
    let mut filter = FactFilter::new().with_limit(limit(params.limit));
    if let Some(kind) = params.kind {
        filter = filter.with_kind(FactKindId::try_new(kind)?);
    }
    if let Some(subject) = params.subject {
        filter = filter.with_subject(subject.parse::<SubjectKey>()?);
    }
    if let Some(status) = params.status {
        let statuses = status
            .split(',')
            .map(|s| s.trim().parse::<FactStatus>())
            .collect::<Result<Vec<_>, _>>()?;
        filter = filter.with_statuses(statuses);
    }
    if let Some(as_of) = params.as_of {
        filter = filter.with_as_of(as_of);
    }
    if let Some(after) = params.after {
        filter = filter.with_after(after);
    }
    Ok(filter)
}

pub(super) async fn search(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<SearchParams>,
) -> Result<Json<FactViewPage>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let caller = caller.with_project(params.project.clone());
    let filter = filter(params)?;
    Ok(Json(service.search_views(&caller, &filter).await?))
}

pub(super) async fn subject(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Path((kind, id)): Path<(String, String)>,
    Query(page): Query<PageParams>,
) -> Result<Json<FactViewPage>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let caller = caller.with_project(page.project);
    let mut filter = FactFilter::new()
        .with_subject(SubjectKey::new(kind, id))
        .with_limit(limit(page.limit));
    if let Some(after) = page.after {
        filter = filter.with_after(after);
    }
    Ok(Json(service.search_views(&caller, &filter).await?))
}

pub(super) async fn enter(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Json(body): Json<EnteredFact>,
) -> Result<(StatusCode, Json<EnterAccepted>), BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let outbox_id = service.enter(&caller, &body).await?;
    Ok((StatusCode::ACCEPTED, Json(EnterAccepted { outbox_id })))
}

pub(super) async fn get(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<BrainFactId>,
    Query(params): Query<ProjectParams>,
) -> Result<Json<FactView>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let caller = caller.with_project(params.project);
    Ok(Json(service.get_view(&caller, &id).await?))
}

pub(super) async fn timeline(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<BrainFactId>,
    Query(params): Query<ProjectParams>,
) -> Result<Json<Vec<FactRevision>>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let caller = caller.with_project(params.project);
    Ok(Json(service.timeline(&caller, &id).await?))
}

pub(super) async fn why(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<BrainFactId>,
    Query(params): Query<WhyParams>,
) -> Result<Json<FactWhy>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let caller = caller.with_project(params.project.clone());
    let mut ctx = RecallCtx::new(caller.user_id.clone(), caller.actor.clone(), Utc::now())
        .with_scopes(state.profile.recall.scopes.clone());
    if let Some(client) = params.client {
        ctx = ctx.with_client(client);
    }
    if let Some(project) = params.project {
        ctx = ctx.with_project(project);
    }
    Ok(Json(service.why(&caller, &id, &ctx).await?))
}
