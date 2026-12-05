//! Who an upload call acts as: the session's user, or the subject of a
//! signed upload token the gate verified, and the trace it is logged under.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::Extensions;
use systemprompt_extension::router::UploadTokenMark;
use systemprompt_identifiers::{TraceId, UserId};
use systemprompt_models::RequestContext;

use crate::http::error::ApiHttpError;

#[derive(Debug, Clone)]
pub(super) struct Uploader {
    pub(super) user: UserId,
    pub(super) trace: TraceId,
}

pub(super) type TokenUploader = UploadTokenMark<Uploader>;

pub(super) fn uploader(extensions: &Extensions) -> Option<Uploader> {
    if let Some(UploadTokenMark(uploader)) = extensions.get::<TokenUploader>() {
        return Some(uploader.clone());
    }
    let ctx = extensions.get::<RequestContext>()?;
    Some(Uploader {
        user: ctx.user_id().clone(),
        trace: ctx.trace_id().clone(),
    })
}

pub(super) fn unauthenticated() -> ApiHttpError {
    ApiHttpError::unauthorized("upload routes need an authenticated session")
}
