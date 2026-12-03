//! `/api/v1/knowledge` over HTTP, its admin console under `/admin`.
//!
//! The user routes read the tree, read and write documents and their
//! language variants, list revisions, move, trash and restore, search,
//! answer, read and change grants, list people to grant and attach and serve
//! files, whole or streamed; the admin routes, under the kernel's admin base
//! (`/api/v1/admin/knowledge`), read the console figures and queue a reindex.
//! With `mcp`, the public signed route ([`signed`]) serves the file a
//! signed link names.
//! [`OpenKnowledge`], the first extractor of every handler, refuses a request
//! with no verified caller with 401 before any path, query or body is read,
//! and hands the handler the backend and the [`KnowledgeRequestCaller`]. Every
//! operation authorizes itself in the backend.
//!
//! The handlers are public so the route tests call them directly.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod access;
pub mod admin;
pub mod assets;
mod error;
mod mount;
pub mod params;
pub mod read;
#[cfg(feature = "mcp")]
pub mod signed;
pub mod write;

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use systemprompt_extension::{FromState, MissingDependency, Resolved};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;

pub use error::KnowledgeHttpError;
pub use mount::{ADMIN_KNOWLEDGE_PATH, KNOWLEDGE_BASE_PATH, admin_routes, user_routes};

use crate::backend::{DynKnowledgeBackend, KnowledgeRequestCaller};

/// Router-scoped state of the knowledge routes: the backend.
#[derive(Debug, Clone)]
pub struct KnowledgeHttpState {
    backend: DynKnowledgeBackend,
}

impl KnowledgeHttpState {
    #[must_use]
    pub const fn new(backend: DynKnowledgeBackend) -> Self {
        Self { backend }
    }
}

impl FromState for KnowledgeHttpState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self { backend: r.get()? })
    }
}

/// The backend and the verified caller of one request.
#[derive(Debug, Clone)]
pub struct OpenKnowledge {
    pub backend: DynKnowledgeBackend,
    pub caller: KnowledgeRequestCaller,
}

impl OpenKnowledge {
    #[must_use]
    pub fn of(state: &KnowledgeHttpState, req_ctx: &RequestContext) -> Self {
        let roles = req_ctx
            .user
            .as_ref()
            .map(|user| user.roles.clone())
            .unwrap_or_default();
        Self {
            backend: Arc::clone(&state.backend),
            caller: KnowledgeRequestCaller::new(req_ctx.user_id().clone(), roles),
        }
    }
}

impl FromRequestParts<KnowledgeHttpState> for OpenKnowledge {
    type Rejection = KnowledgeHttpError;

    fn from_request_parts(
        parts: &mut Parts,
        state: &KnowledgeHttpState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let opened = parts
            .extensions
            .get::<RequestContext>()
            .map(|req_ctx| Self::of(state, req_ctx))
            .ok_or_else(|| KnowledgeHttpError::from(ApiError::unauthorized("no verified caller")));
        std::future::ready(opened)
    }
}
