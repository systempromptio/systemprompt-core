//! The routes that act: approve one write, run one call, republish the page.
//!
//! A body that does not parse is answered `bad_request` without an audit row,
//! because it names nothing to record; every call past that is audited by
//! `run_call`. A publish lands through the document service as the viewer,
//! byte for byte, so the page keeps its scripts; comments anchored in the old
//! page detach rather than block it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::request::Parts;
// JSON: MCP-protocol boundary, a tool's result is schema-less.
use serde_json::Value;
use systemprompt_documents::live_pages::{
    LivePageRefusal, admit_publish, approve as approve_call, run_call,
};
use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::model::Media;
use systemprompt_files::documents::models::{RevisionAttribution, RevisionOrigin};
use systemprompt_files::documents::revision::CommitBody;
use systemprompt_files::documents::service::{Author, CommentPolicy, CommitOutcome, CommitRequest};
use systemprompt_models::documents::ActorKind;
use systemprompt_models::documents::live_pages::{
    ApprovalGrant, ApproveRequest, CallRequest, LivePageCode, PublishRequest, Published, is_name,
};

use super::page::{document_id, page, viewer};
use super::{LivePagesState, Refused};

const MESSAGE: &str = "Published from the page";

fn parsed<T: serde::de::DeserializeOwned>(
    body: &[u8],
    shape: &'static str,
) -> Result<T, LivePageRefusal> {
    serde_json::from_slice(body)
        .map_err(|_unparsed| LivePageRefusal::new(LivePageCode::BadRequest, shape))
}

fn named(server: &str, tool: &str) -> Result<(), LivePageRefusal> {
    if is_name(server) && is_name(tool) {
        Ok(())
    } else {
        Err(LivePageRefusal::new(
            LivePageCode::BadRequest,
            "`server` and `tool` are MCP names",
        ))
    }
}

pub(super) async fn approve(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
    body: Bytes,
) -> Result<Json<ApprovalGrant>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let document = document_id(&id)?;
    let body: ApproveRequest = parsed(&body, "the body is `{server, tool, input}`")?;
    named(body.server.as_str(), body.tool.as_str())?;
    let page = page(&state, &viewer, document).await?;
    Ok(Json(
        approve_call(page.call(&state, &viewer), &body, chrono::Utc::now()).await?,
    ))
}

// JSON: MCP-protocol boundary, the tool's result as the page receives it.
pub(super) async fn call(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
    body: Bytes,
) -> Result<Json<Value>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let document = document_id(&id)?;
    let body: CallRequest = parsed(
        &body,
        "the body is `{server, tool, input, approval, cache}`",
    )?;
    named(body.server.as_str(), body.tool.as_str())?;
    let page = page(&state, &viewer, document).await?;
    Ok(Json(
        run_call(page.call(&state, &viewer), &body, chrono::Utc::now()).await?,
    ))
}

pub(super) async fn publish(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
    body: Bytes,
) -> Result<Json<Published>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let document = document_id(&id)?;
    let body: PublishRequest = parsed(&body, "the body is `{html, base_revision}`")?;
    let page = page(&state, &viewer, document).await?;
    let head = admit_publish(
        page.capabilities(),
        page.view.document.format,
        page.view.my_access,
        page.view.document.head_revision_id.as_ref(),
        &body,
    )?;
    let request = CommitRequest {
        document_id: page.document.clone(),
        base_revision: Some(head),
        body: CommitBody::Bytes(body.html.into_bytes()),
        author: Author {
            actor_kind: ActorKind::User,
            origin: RevisionOrigin::Api,
            attribution: RevisionAttribution::default(),
        },
        message: Some(MESSAGE.to_owned()),
        lock_holder: None,
        comments: CommentPolicy::detach(),
        op_id: None,
        media: Media::new(),
    };
    let committed = state
        .documents
        .service
        .commit(&viewer.user, request, &viewer.trace)
        .await;
    Ok(Json(landed(committed)?))
}

fn landed(committed: Result<CommitOutcome, DocumentsError>) -> Result<Published, LivePageRefusal> {
    match committed {
        Ok(CommitOutcome::Committed(landed) | CommitOutcome::Merged(landed)) => Ok(Published {
            version: landed.revision.id.clone(),
        }),
        Ok(CommitOutcome::Conflict { head, .. }) => Err(LivePageRefusal::conflict(head.id.clone())),
        Err(DocumentsError::Forbidden { .. }) => Err(LivePageRefusal::new(
            LivePageCode::NotWriter,
            "the viewer cannot edit this page",
        )),
        Err(DocumentsError::TooLarge { .. }) => Err(LivePageRefusal::new(
            LivePageCode::TooLarge,
            "the page is larger than this document may be",
        )),
        Err(
            error @ (DocumentsError::ContentRefused { .. } | DocumentsError::InvalidParams { .. }),
        ) => Err(LivePageRefusal::told(
            LivePageCode::InvalidContent,
            error.to_string(),
        )),
        Err(error) => {
            tracing::error!(%error, "the document service refused a page's publish");
            Err(LivePageRefusal::new(
                LivePageCode::Internal,
                "the page could not be published",
            ))
        },
    }
}
