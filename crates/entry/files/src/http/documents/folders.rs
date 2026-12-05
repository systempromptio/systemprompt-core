//! `/api/v1/document-folders`: listing, creating, renaming, moving,
//! setting the agent edit policy of, and deleting folders, and the router
//! that serves them with their sharing, inheritance and agent-cap routes. A
//! remote role sends no folder write ([`refuse_role_writes`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json, Router, routing};
use serde::Deserialize;
use systemprompt_files::documents::service::{FolderUpdateRequest, NewFolderRequest};
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::documents::AgentEditPolicy;

use super::caller::caller;
use super::items::{FolderTarget, folder_target};
use super::listing::ListQuery;
use super::views::FolderJson;
use super::{DocumentsState, actor_scope, agent_cap, folder_inherit, folder_sharing, step_up_of};
use systemprompt_documents::http::error::DocumentsResult;
use systemprompt_extension::router::role_hold::refuse_role_writes;

pub fn folders_router(state: DocumentsState) -> Router {
    let stepped_up = step_up_of(&state);
    Router::new()
        .route("/", routing::get(list).post(create))
        .route(
            "/{id}",
            routing::patch(update).merge(stepped_up(routing::delete(delete))),
        )
        .route(
            "/{id}/grants",
            routing::get(folder_sharing::list_grants).merge(stepped_up(
                routing::post(folder_sharing::share).delete(folder_sharing::revoke),
            )),
        )
        .route("/{id}/access", routing::get(folder_sharing::access))
        .route(
            "/{id}/inherit",
            routing::get(folder_inherit::get_inherit)
                .merge(stepped_up(routing::put(folder_inherit::put_inherit))),
        )
        .route(
            "/{id}/agent-cap",
            routing::get(agent_cap::get_folder)
                .merge(stepped_up(routing::put(agent_cap::put_folder))),
        )
        .route_layer(axum::middleware::from_fn(refuse_role_writes))
        .route_layer(axum::middleware::from_fn(actor_scope::scope))
        .with_state(state)
}

fn folder(raw: &str) -> DocumentsResult<DocumentFolderId> {
    Ok(DocumentFolderId::try_new(raw)?)
}

pub(super) async fn list(
    state: State<DocumentsState>,
    req_ctx: Extension<RequestContext>,
    query: Query<ListQuery>,
) -> DocumentsResult<Response> {
    Ok(super::listing::list(state, req_ctx, query)
        .await?
        .into_response())
}

#[derive(Debug, Deserialize)]
pub(super) struct CreateBody {
    #[serde(default)]
    parent_id: Option<DocumentFolderId>,
    name: String,
}

pub(super) async fn create(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Json(body): Json<CreateBody>,
) -> DocumentsResult<Response> {
    let who = caller(&state, &req_ctx).await?;
    let request = NewFolderRequest {
        parent: body.parent_id,
        name: body.name,
    };
    let created = state
        .service
        .create_folder(&who.user, request, &who.trace)
        .await?;
    Ok((StatusCode::CREATED, Json(FolderJson::from(created))).into_response())
}

#[derive(Debug, Deserialize)]
pub(super) struct UpdateBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "folder_target")]
    parent_id: FolderTarget,
    #[serde(default)]
    agent_edit_policy: Option<AgentEditPolicy>,
}

pub(super) async fn update(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
    Json(body): Json<UpdateBody>,
) -> DocumentsResult<Json<FolderJson>> {
    let who = caller(&state, &req_ctx).await?;
    let id = folder(&id)?;
    let request = FolderUpdateRequest {
        name: body.name,
        parent: body.parent_id.into_move(),
        agent_edit_policy: body.agent_edit_policy,
    };
    if request.is_empty() {
        return Err(ApiError::bad_request(
            "give a new `name`, a `parent_id` or an `agent_edit_policy`",
        )
        .into());
    }
    let updated = state
        .service
        .update_folder(&who.user, &id, request, &who.trace)
        .await?;
    Ok(Json(FolderJson::from(updated)))
}

#[derive(Debug, Deserialize)]
pub(super) struct DeleteQuery {
    #[serde(default)]
    recursive: bool,
}

pub(super) async fn delete(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
    Query(query): Query<DeleteQuery>,
) -> DocumentsResult<StatusCode> {
    let who = caller(&state, &req_ctx).await?;
    let id = folder(&id)?;
    state
        .service
        .delete_folder(&who.user, &id, query.recursive, &who.trace)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
