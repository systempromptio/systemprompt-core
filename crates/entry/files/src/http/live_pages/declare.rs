//! `PUT .../manifest`: an author declares what a live page calls.
//!
//! The body is the page's capabilities (`{}` clears them). The page is read
//! as the author, so a page they cannot see is a 404; the declaration is then
//! checked and written by the app layer
//! ([`declare`](systemprompt_documents::live_pages::declare)) with the
//! author's own session, so each declared tool is one their session lists.
//! The answer is the manifest as a viewer now reads it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::request::Parts;
use systemprompt_documents::live_pages::{
    Declaration, DeclaredPage, LivePageActor, LivePageRefusal, declare as write_manifest,
};
use systemprompt_models::documents::live_pages::{
    Capabilities, LivePageCode, LivePageManifestView,
};

use super::page::{document_id, page, viewer};
use super::{LivePagesState, Refused};

pub(super) async fn declare(
    State(state): State<LivePagesState>,
    Path(id): Path<String>,
    parts: Parts,
    body: Bytes,
) -> Result<Json<LivePageManifestView>, Refused> {
    let viewer = viewer(&state, &parts).await?;
    let capabilities: Capabilities = serde_json::from_slice(&body).map_err(|_unparsed| {
        LivePageRefusal::new(
            LivePageCode::BadRequest,
            "the body is the page's capabilities",
        )
    })?;
    let page = page(&state, &viewer, document_id(&id)?).await?;
    let declaration = Declaration {
        live: &state.live,
        store: state.store.as_ref(),
        tools: state.tools.as_ref(),
        author: LivePageActor {
            user: &viewer.user,
            session: Some(&viewer.session),
        },
    };
    let declared = DeclaredPage {
        document: &page.document,
        format: page.view.document.format,
        access: page.view.my_access,
    };
    write_manifest(declaration, declared, &capabilities).await?;
    let stored = state
        .store
        .find_manifest(&page.document)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    let capabilities = stored.as_ref().map(|stored| &stored.capabilities);
    Ok(Json(LivePageManifestView {
        declared: stored.is_some(),
        servers: state.live.names(capabilities),
        contract: stored
            .as_ref()
            .map(|stored| stored.contract_version.clone()),
        capabilities: stored.map(|stored| stored.capabilities),
    }))
}
