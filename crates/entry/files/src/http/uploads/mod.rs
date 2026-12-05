//! `/api/v1/uploads`: resumable uploads that end in a content-addressed
//! document blob.
//!
//! `POST /` opens a session (`{name, mime, size, sha256}`) and answers its
//! part size and expiry; `PUT /{id}/parts/{n}` streams one part (any order,
//! retry freely); `GET /{id}` reports progress and the missing parts;
//! `POST /{id}/complete` verifies the hash, runs the content checks and
//! answers the `blob_ref`; `DELETE /{id}` aborts; `GET /{id}/content`
//! streams the completed blob with `Range` support. Every route also
//! accepts a signed `access_token` query instead of a session (see
//! `gate`). A remote role's write is refused before its handler. Handlers
//! are thin over [`UploadService`].
//!
//! [`UploadService`]: systemprompt_files::uploads::UploadService
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod content;
mod error;
mod gate;
mod handlers;
mod principal;
mod views;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post, put};
use systemprompt_extension::router::role_hold::refuse_role_writes;
use systemprompt_models::ApiPaths;

use crate::http::documents::DocumentsState;

const PART_BODY_SLACK: u64 = 64 * 1024;

fn routes(state: &DocumentsState) -> Router<DocumentsState> {
    let part_limit = state
        .uploads
        .limits()
        .part_size_bytes
        .saturating_add(PART_BODY_SLACK);
    Router::new()
        .route("/", post(handlers::create))
        .route("/{id}", get(handlers::status).delete(handlers::abort))
        .route(
            ApiPaths::uploads_relative(ApiPaths::UPLOAD_PART_ROUTE),
            put(handlers::put_part).layer(DefaultBodyLimit::max(
                usize::try_from(part_limit).unwrap_or(usize::MAX),
            )),
        )
        .route(
            ApiPaths::uploads_relative(ApiPaths::UPLOAD_COMPLETE_ROUTE),
            post(handlers::complete),
        )
        .route(
            "/{id}/content",
            get(content::content).head(content::content),
        )
}

pub fn router(state: DocumentsState) -> Router {
    routes(&state)
        .route_layer(axum::middleware::from_fn(refuse_role_writes))
        .with_state(state)
}

pub fn with_upload_tokens(router: Router, state: DocumentsState) -> Router {
    let gate_state = gate::GateState {
        tokened: routes(&state).with_state(state.clone()),
        documents: state,
    };
    Router::new()
        .fallback_service(router)
        .layer(axum::middleware::from_fn_with_state(gate_state, gate::gate))
}
