//! Comment threads on one document: list, create (a node anchor with an
//! optional quote and range of engine cursors, a sheet node with an A1 cell
//! range, or a reply by `parent_id`, with optional mentions), resolve,
//! reopen, edit (the author's body and mentions) and delete. A remote role's
//! new comment is held for its owner (`role_hold`) and must be a node anchor
//! with an optional quote and nothing else.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Deserialize;
use systemprompt_documents::attribution::edit_origin;
use systemprompt_documents::views::{CommentItem, CommentOutput, comments_view};
use systemprompt_files::documents::models::{CellRange, CommentAnchor, CommentRange};
use systemprompt_files::documents::service::{
    CommentRequest, DeleteCommentRequest, EditCommentRequest, MentionOption, ReopenCommentRequest,
    ResolveCommentRequest,
};
use systemprompt_identifiers::{
    DocumentCommentId, DocumentId, DocumentNodeId, DocumentRevisionId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::documents::client::DriveAnchor;
use systemprompt_models::notifications::Attention;
use systemprompt_models::sessions::DriveWrite;

use super::caller::{api_comment_origin, caller};
use super::items::document_id;
use super::{DocumentsState, role_hold};
use systemprompt_documents::http::error::{DocumentsHttpError, DocumentsResult};

pub(super) async fn list(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
) -> DocumentsResult<Json<CommentOutput>> {
    let who = caller(&state, &req_ctx).await?;
    let id = document_id(&id)?;
    Ok(Json(
        comments_view(
            &state.service,
            state.contexts.as_ref(),
            &who.user,
            &id,
            &who.trace,
        )
        .await?,
    ))
}

#[derive(Debug, Deserialize)]
pub(super) struct AnchorBody {
    node: DocumentNodeId,
    #[serde(default)]
    find: Option<String>,
    #[serde(default)]
    nth: Option<i32>,
    #[serde(default)]
    range: Option<CommentRange>,
    #[serde(default)]
    cells: Option<CellRange>,
}

#[derive(Debug, Deserialize)]
pub(super) struct MentionOptionBody {
    user_id: UserId,
    attention: Attention,
}

fn mention_options(options: Vec<MentionOptionBody>) -> Vec<MentionOption> {
    options
        .into_iter()
        .map(|option| MentionOption {
            user_id: option.user_id,
            attention: option.attention,
        })
        .collect()
}

#[derive(Debug, Deserialize)]
pub(super) struct CommentBody {
    #[serde(default)]
    anchor: Option<AnchorBody>,
    body: String,
    #[serde(default)]
    mentions: Vec<UserId>,
    #[serde(default)]
    mention_options: Vec<MentionOptionBody>,
    #[serde(default)]
    parent_id: Option<DocumentCommentId>,
}

impl CommentBody {
    fn held_write(&self, document_id: &DocumentId) -> Option<DriveWrite> {
        let anchor = self.anchor.as_ref()?;
        let plain = anchor.nth.is_none()
            && anchor.range.is_none()
            && anchor.cells.is_none()
            && self.mentions.is_empty()
            && self.mention_options.is_empty()
            && self.parent_id.is_none();
        plain.then(|| DriveWrite::Comment {
            document_id: document_id.clone(),
            body: self.body.clone(),
            anchor: DriveAnchor {
                node: anchor.node.as_str().to_owned(),
                find: anchor.find.clone(),
            },
        })
    }
}

pub(super) async fn create(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<CommentBody>,
) -> DocumentsResult<Response> {
    let who = caller(&state, &req_ctx).await?;
    let document = document_id(&id)?;
    let held =
        role_hold::admit(&state, &req_ctx, &who, &headers, body.held_write(&document)).await?;
    let ran: DocumentsResult<Response> = async move {
        let origin = api_comment_origin(&state, &req_ctx, &headers).await?;
        let (anchor, range) = body
            .anchor
            .map(|anchor| {
                let node = CommentAnchor {
                    node: anchor.node,
                    find: anchor.find,
                    nth: anchor.nth,
                    cells: anchor.cells,
                };
                (node, anchor.range)
            })
            .unzip();
        let request = CommentRequest {
            document,
            anchor,
            range: range.flatten(),
            body: body.body,
            mentions: body.mentions,
            mention_options: mention_options(body.mention_options),
            parent_id: body.parent_id,
        };
        let comment = state
            .service
            .create_comment_from(&who.user, request, &origin, &who.trace)
            .await?;
        Ok::<_, DocumentsHttpError>(
            (StatusCode::CREATED, Json(CommentItem::from(comment))).into_response(),
        )
    }
    .await;
    held.settle(ran)
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct ResolveBody {
    #[serde(default)]
    answering: Option<DocumentRevisionId>,
}

pub(super) async fn resolve(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path((id, comment)): Path<(String, String)>,
    body: Option<Json<ResolveBody>>,
) -> DocumentsResult<Json<CommentItem>> {
    let who = caller(&state, &req_ctx).await?;
    let answering = body.and_then(|Json(body)| body.answering);
    let request = ResolveCommentRequest {
        document: document_id(&id)?,
        comment: DocumentCommentId::try_new(&comment)?,
        answering,
    };
    let resolved = state
        .service
        .resolve_comment(&who.user, request, &who.trace)
        .await?;
    Ok(Json(CommentItem::from(resolved)))
}

pub(super) async fn reopen(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path((id, comment)): Path<(String, String)>,
) -> DocumentsResult<Json<CommentItem>> {
    let who = caller(&state, &req_ctx).await?;
    let request = ReopenCommentRequest {
        document: document_id(&id)?,
        comment: DocumentCommentId::try_new(&comment)?,
    };
    let reopened = state
        .service
        .reopen_comment(&who.user, request, &who.trace)
        .await?;
    Ok(Json(CommentItem::from(reopened)))
}

#[derive(Debug, Deserialize)]
pub(super) struct EditBody {
    body: String,
    #[serde(default)]
    mentions: Vec<UserId>,
    #[serde(default)]
    mention_options: Vec<MentionOptionBody>,
}

pub(super) async fn edit(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path((id, comment)): Path<(String, String)>,
    Json(body): Json<EditBody>,
) -> DocumentsResult<Json<CommentItem>> {
    let who = caller(&state, &req_ctx).await?;
    let request = EditCommentRequest {
        document: document_id(&id)?,
        comment: DocumentCommentId::try_new(&comment)?,
        body: body.body,
        mentions: body.mentions,
        mention_options: mention_options(body.mention_options),
    };
    let origin = edit_origin(&req_ctx);
    let edited = state
        .service
        .edit_comment_from(&who.user, request, &origin, &who.trace)
        .await?;
    Ok(Json(CommentItem::from(edited)))
}

pub(super) async fn delete(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path((id, comment)): Path<(String, String)>,
) -> DocumentsResult<StatusCode> {
    let who = caller(&state, &req_ctx).await?;
    let request = DeleteCommentRequest {
        document: document_id(&id)?,
        comment: DocumentCommentId::try_new(&comment)?,
    };
    state
        .service
        .delete_comment(&who.user, request, &who.trace)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
