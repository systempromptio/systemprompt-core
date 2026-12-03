//! The manifest and the viewer's permissions on a live page.
//!
//! `GET .../manifest` says whether a document is a live page and names its
//! servers. `GET .../permissions` answers what the page declares and what
//! its viewer decided; `POST` records `granted` or `denied` for
//! `mcp:<server>` or every declared server with `mcp`; `DELETE
//! .../permissions/{scope}` forgets it, so the next call asks again.
//! Denying or forgetting drops the viewer's cached results from those servers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::request::Parts;
use systemprompt_documents::live_pages::{
    ConsentRecord, LivePageRefusal, mcp_scope, scope_states, servers_in,
};
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::documents::live_pages::{
    ConsentDecision, DecideRequest, LivePageCode, LivePageManifestView, LivePagePermissions,
    LivePageViewer,
};

use super::page::{Viewer, document_id, forget, page, viewer};
use super::{LivePagesState, Refused};

pub(super) async fn manifest(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
) -> Result<Json<LivePageManifestView>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let page = page(&state, &viewer, document_id(&id)?).await?;
    Ok(Json(LivePageManifestView {
        declared: page.manifest.is_some(),
        servers: state.live.names(page.capabilities()),
        contract: page
            .manifest
            .as_ref()
            .map(|stored| stored.contract_version.clone()),
        capabilities: page.manifest.map(|stored| stored.capabilities),
    }))
}

pub(super) async fn permissions(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
) -> Result<Json<LivePagePermissions>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    Ok(Json(answer(&state, &viewer, &id).await?))
}

pub(super) async fn decide(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
    body: Bytes,
) -> Result<Json<LivePagePermissions>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let body: DecideRequest = serde_json::from_slice(&body).map_err(|_unparsed| {
        LivePageRefusal::new(LivePageCode::BadRequest, "the body is `{scope, decision}`")
    })?;
    let page = page(&state, &viewer, document_id(&id)?).await?;
    for server in servers_in(page.capabilities(), &body.scope)? {
        let consent = ConsentRecord {
            scope: mcp_scope(&server),
            granted: body.decision == ConsentDecision::Granted,
        };
        state
            .store
            .set_consent(&viewer.user.id, &page.document, &consent)
            .await
            .map_err(|error| LivePageRefusal::internal(&error))?;
        if !consent.granted {
            forget(&state, &viewer, &page.document, Some(&server)).await;
        }
    }
    Ok(Json(answer(&state, &viewer, &id).await?))
}

pub(super) async fn revoke(
    State(state): State<LivePagesState>,
    Path((id, scope)): Path<(String, String)>,
    parts: Parts,
) -> Result<Json<LivePagePermissions>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let page = page(&state, &viewer, document_id(&id)?).await?;
    for server in servers_in(page.capabilities(), &scope)? {
        state
            .store
            .delete_consent(&viewer.user.id, &page.document, &mcp_scope(&server))
            .await
            .map_err(|error| LivePageRefusal::internal(&error))?;
        forget(&state, &viewer, &page.document, Some(&server)).await;
    }
    Ok(Json(answer(&state, &viewer, &id).await?))
}

async fn answer(
    state: &LivePagesState,
    viewer: &Viewer,
    id: &str,
) -> Result<LivePagePermissions, LivePageRefusal> {
    let page = page(state, viewer, document_id(id)?).await?;
    let consents = state
        .store
        .list_consents(&viewer.user.id, &page.document)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    Ok(LivePagePermissions {
        states: scope_states(page.capabilities(), &consents),
        servers: state.live.names(page.capabilities()),
        revision: page.view.document.head_revision_id.clone(),
        writer: page.view.my_access >= AccessLevel::Edit,
        viewer: LivePageViewer {
            id: viewer.user.id.clone(),
            name: viewer.user.username.clone(),
            email: Some(viewer.user.email.clone()).filter(|email| !email.is_empty()),
            owner: page.view.document.owner_user_id == viewer.user.id,
        },
        contract_version: page
            .manifest
            .as_ref()
            .map(|stored| stored.contract_version.clone()),
        capabilities: page.manifest.map(|stored| stored.capabilities),
    })
}
