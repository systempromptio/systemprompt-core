//! The engine's half of a host that holds some sessions as rows only: the
//! loader it reads a session's content with, the load itself, the
//! reconciliation of sessions that arrived from the record, and the reads of
//! a session's content (messages, artifacts) that load it first.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_models::session::{Artifact, ArtifactId, MessagePage, MessageWithParts};

use crate::run::engine::Engine;
use crate::run::error::EngineError;
use crate::run::load::{self, SessionLoader};
use crate::run::start::reconcile;
use crate::store::SessionId;

impl Engine {
    // Why: The loader every operation on a session held as rows only awaits
    // first; `None` removes it, and such a session then fails to load.
    pub fn set_loader(&self, loader: Option<Arc<dyn SessionLoader>>) {
        self.loading.set(loader);
    }

    // Why: Loads the session's content when the store holds its root as rows
    // only; does nothing otherwise.
    pub async fn load(&self, session: &SessionId) -> Result<(), EngineError> {
        load::ensure(&self.inner, &self.loading, session).await
    }

    // Why: Gives up the writer slots that a stopped process holds in the
    // sessions the store holds now, for a host that restored sessions from the
    // record after the engine started.
    pub async fn reconcile(&self) {
        reconcile::sweep(&self.inner).await;
    }

    pub async fn messages(
        &self,
        session: &SessionId,
    ) -> Result<Vec<MessageWithParts>, EngineError> {
        self.load(session).await?;
        let id = session.clone();
        self.inner
            .db
            .run(move |store| store.messages(&id, &MessagePage::all()))
            .await
    }

    pub async fn artifacts(&self, session: &SessionId) -> Result<Vec<Artifact>, EngineError> {
        self.load(session).await?;
        let id = session.clone();
        self.inner.db.run(move |store| store.artifacts(&id)).await
    }

    // Why: An artifact is named only by a session's loaded content, so its
    // session is loaded already; the read goes through the engine so a host
    // needs no store handle for it.
    pub async fn artifact(&self, id: &ArtifactId) -> Result<Option<Artifact>, EngineError> {
        let key = id.clone();
        self.inner
            .db
            .run(move |store| store.get_artifact(&key))
            .await
    }
}
