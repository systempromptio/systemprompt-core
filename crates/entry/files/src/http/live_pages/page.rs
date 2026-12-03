//! The viewer of a live-page request and the page they asked about.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::request::Parts;
use systemprompt_documents::live_pages::{LivePageCall, LivePageRefusal, StoredManifest};
use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::service::DocumentView;
use systemprompt_identifiers::{DocumentId, TraceId};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::{Capabilities, LivePageCode};

use super::LivePagesState;

pub(super) struct Viewer {
    pub(super) user: AuthenticatedUser,
    pub(super) trace: TraceId,
    pub(super) session: RequestContext,
}

pub(super) struct Page {
    pub(super) document: DocumentId,
    pub(super) view: DocumentView,
    pub(super) manifest: Option<StoredManifest>,
}

impl Page {
    pub(super) fn capabilities(&self) -> Option<&Capabilities> {
        self.manifest.as_ref().map(|stored| &stored.capabilities)
    }

    pub(super) fn call<'a>(
        &'a self,
        state: &'a LivePagesState,
        viewer: &'a Viewer,
    ) -> LivePageCall<'a> {
        LivePageCall {
            live: &state.live,
            store: state.store.as_ref(),
            tools: state.tools.as_ref(),
            viewer: &viewer.user,
            session: Some(&viewer.session),
            document: &self.document,
            manifest: self.capabilities(),
        }
    }
}

const fn not_found() -> LivePageRefusal {
    LivePageRefusal::new(LivePageCode::NotFound, "document not found")
}

pub(super) async fn viewer(
    state: &LivePagesState,
    parts: &Parts,
) -> Result<Viewer, LivePageRefusal> {
    let reauth = || LivePageRefusal::new(LivePageCode::Reauth, "sign in again to use this page");
    let context = parts
        .extensions
        .get::<RequestContext>()
        .ok_or_else(reauth)?;
    let found = state
        .documents
        .users
        .find_by_id(context.user_id())
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    match found {
        Some(user) if user.is_active => Ok(Viewer {
            user: AuthenticatedUser::from_provider_user(user),
            trace: context.trace_id().clone(),
            session: context.clone(),
        }),
        _ => Err(reauth()),
    }
}

pub(super) fn document_id(raw: &str) -> Result<DocumentId, LivePageRefusal> {
    DocumentId::try_new(raw).map_err(|_invalid| not_found())
}

pub(super) async fn page(
    state: &LivePagesState,
    viewer: &Viewer,
    document: DocumentId,
) -> Result<Page, LivePageRefusal> {
    let lookup = state
        .documents
        .service
        .get(&viewer.user, &document, &viewer.trace)
        .await;
    let view = match lookup {
        Ok(view) => view,
        Err(
            DocumentsError::Forbidden { .. }
            | DocumentsError::NotFound { .. }
            | DocumentsError::Trashed { .. },
        ) => {
            forget(state, viewer, &document, None).await;
            return Err(not_found());
        },
        Err(error) => {
            tracing::error!(%error, "the document service failed a live-page view check");
            return Err(LivePageRefusal::new(
                LivePageCode::Internal,
                "the document could not be checked",
            ));
        },
    };
    let manifest = state
        .store
        .find_manifest(&document)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    Ok(Page {
        document,
        view,
        manifest,
    })
}

pub(super) async fn forget(
    state: &LivePagesState,
    viewer: &Viewer,
    document: &DocumentId,
    server: Option<&systemprompt_identifiers::McpServerId>,
) {
    if let Err(error) = state
        .store
        .delete_cached_calls(&viewer.user.id, document, server)
        .await
    {
        tracing::warn!(%error, "a viewer's cached page results were not dropped");
    }
}
