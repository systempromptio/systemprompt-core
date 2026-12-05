//! Signed upload tokens: a request carrying one, in the `x-upload-token`
//! header or (for a client that cannot set headers) the `access_token`
//! query, is answered here, before the session middleware. The token must
//! verify for the upload audience and its `purpose` must name the upload in
//! the path. A write token opens only that upload's part PUTs, completion
//! and progress; a download token only its `GET`/`HEAD /{id}/content`. The
//! request is then marked with the token's subject ([`UploadTokenMark`]), whose
//! account must still be active, and passed on: the mount lets a marked
//! request past the session user tier, so it is served unauthenticated by
//! session as that subject. A token that does not verify, or names another
//! upload or action, is refused here. Every other request passes through
//! unmarked.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::Request;
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_documents::download::DOWNLOAD_TOKEN_QUERY;
use systemprompt_documents::upload_links::{UPLOAD_TOKEN_HEADER, purpose_permits};
use systemprompt_extension::router::UploadTokenMark;
use systemprompt_identifiers::{DocumentUploadId, TraceId, UserId};
use systemprompt_models::api::ApiError;

use super::principal::Uploader;
use crate::http::documents::DocumentsState;
use crate::http::error::ApiHttpError;

fn token(request: &Request) -> Option<String> {
    let header = request
        .headers()
        .get(UPLOAD_TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    header.or_else(|| {
        let query = request.uri().query()?;
        url::form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == DOWNLOAD_TOKEN_QUERY)
            .map(|(_, value)| value.into_owned())
    })
}

pub(super) async fn gate(state: DocumentsState, mut request: Request, next: Next) -> Response {
    let Some(token) = token(&request) else {
        return next.run(request).await;
    };
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    match authorize(&state, &token, &method, &path).await {
        Ok(uploader) => {
            request.extensions_mut().insert(UploadTokenMark(uploader));
            next.run(request).await
        },
        Err(error) => error.into_response(),
    }
}

async fn authorize(
    state: &DocumentsState,
    token: &str,
    method: &Method,
    path: &str,
) -> Result<Uploader, ApiHttpError> {
    let claims = state.tokens.verify_upload(token).map_err(|source| {
        ApiError::unauthorized("upload link is invalid or has expired").with_source(source)
    })?;
    let path = path.trim_matches('/');
    let (id, rest) = path.split_once('/').unwrap_or((path, ""));
    let id = DocumentUploadId::try_new(id)?;
    let allowed = purpose_permits(claims.custom.purpose.as_deref(), method, rest, &id);
    if !allowed {
        return Err(ApiHttpError::forbidden(
            "upload token is not for this upload or action",
        ));
    }
    let user = UserId::try_new(claims.registered.sub)?;
    match state.users.find_by_id(&user).await {
        Ok(Some(account)) if account.is_active => Ok(Uploader {
            user,
            trace: TraceId::generate(),
        }),
        Ok(_) => Err(ApiHttpError::unauthorized("account is not active")),
        Err(source) => Err(ApiError::internal("upload caller lookup failed", source).into()),
    }
}
