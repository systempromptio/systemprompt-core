//! `/api/v1/document-folders`: listing, creating, renaming, moving,
//! setting the agent edit policy of, and deleting folders, with their sharing,
//! inheritance and agent-cap routes.
//!
//! [`folders_routes`] is the route set the `files-http` member contributes:
//! the user gate with a person's UI session context and the `documents` rate
//! scope on the content budget, in the content-and-misc role group, mounted
//! while `files.documents.enabled` is on. It selects the session cookie's
//! same-origin scope and the role hold (no folder route maps a role write, so
//! a remote role sends none), and the RFC 9470 recent sign-in step-up on the
//! delete, grant, revoke, inherit and agent-cap writes. Each handler runs as
//! the request's actor ([`actor_scope::act`]). [`folders_router`] serves the
//! same handlers behind the same checks as one router ([`refuse_role_writes`],
//! [`actor_scope::scope`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::handler::Handler;
use axum::http::{Method, StatusCode};
use axum::middleware::from_fn;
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
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteCondition, RouteLimits, RouteSet, RouteSetBuilder,
    RouteSpec, StepUp, StepUpWindow,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, ProtectionLayer, RateBudget, RateLimit, RouteGroup,
};

const FOLDERS: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::UserUi,
    RouteLimits {
        rate: RateLimit::new("documents", RateBudget::Content),
        body: BodyLimit::Default,
    },
);

const RECENT_SIGN_IN: StepUp = StepUp::RecentSignIn(StepUpWindow::UiSession);

#[must_use]
pub fn folders_routes() -> RouteSet {
    let folders = RouteSet::at::<DocumentsState>(
        BasePath::Api(ApiBase::DocumentFolders),
        RouteGroup::ContentAndMisc,
    )
    .layer(ProtectionLayer::SameOriginActorScope)
    .layer(ProtectionLayer::RoleHold)
    .when(RouteCondition::DocumentsEnabled);
    folder_sharing_routes(folder_item_routes(folders)).build()
}

fn folder_item_routes(folders: RouteSetBuilder<DocumentsState>) -> RouteSetBuilder<DocumentsState> {
    folders
        .route(
            Method::GET,
            "/",
            list.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::POST,
            "/",
            create.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::PATCH,
            "/{id}",
            update.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::DELETE,
            "/{id}",
            delete.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::GET,
            "/{id}/agent-cap",
            agent_cap::get_folder.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::PUT,
            "/{id}/agent-cap",
            agent_cap::put_folder.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .step_up(RECENT_SIGN_IN)
}

fn folder_sharing_routes(
    folders: RouteSetBuilder<DocumentsState>,
) -> RouteSetBuilder<DocumentsState> {
    folders
        .route(
            Method::GET,
            "/{id}/grants",
            folder_sharing::list_grants.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::POST,
            "/{id}/grants",
            folder_sharing::share.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::DELETE,
            "/{id}/grants",
            folder_sharing::revoke.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::GET,
            "/{id}/access",
            folder_sharing::access.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::GET,
            "/{id}/inherit",
            folder_inherit::get_inherit.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .route(
            Method::PUT,
            "/{id}/inherit",
            folder_inherit::put_inherit.layer(from_fn(actor_scope::act)),
            FOLDERS,
        )
        .step_up(RECENT_SIGN_IN)
}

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
