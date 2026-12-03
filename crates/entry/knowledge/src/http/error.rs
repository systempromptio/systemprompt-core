//! [`KnowledgeHttpError`]: the one mapping of knowledge failures onto the
//! HTTP error envelope.
//!
//! An unknown target is 404, a refusal 403, a moved variant 409 with the
//! [`KnowledgeRevisionConflict`] as the envelope's `details`, a taken slug
//! 409 with the `slug_taken` key, an invalid
//! input 422, an oversized file 413, search, answers or storage being down
//! 503, and anything else the fixed 500 body with the cause logged once.
//! Every refusal carries the stable `error_key` of
//! [`KnowledgeFailure::key`].
//!
//! [`KnowledgeRevisionConflict`]: systemprompt_models::knowledge::exchange::KnowledgeRevisionConflict
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::capability_error_response;
use systemprompt_extension::router::{ApiHttpError, IntoApiError};
use systemprompt_models::api::ApiError;

use crate::backend::KnowledgeFailure;

/// A knowledge route failure, rendered through the shared API error envelope.
#[derive(Debug)]
pub struct KnowledgeHttpError(Box<ApiHttpError>);

impl KnowledgeHttpError {
    #[must_use]
    pub fn into_inner(self) -> ApiError {
        (*self.0).into_inner()
    }
}

impl IntoApiError for KnowledgeHttpError {
    fn into_api_error(self) -> ApiError {
        self.into_inner()
    }
}

capability_error_response!(KnowledgeHttpError);

impl From<ApiError> for KnowledgeHttpError {
    fn from(error: ApiError) -> Self {
        Self(Box::new(ApiHttpError::from(error)))
    }
}

impl From<KnowledgeFailure> for KnowledgeHttpError {
    fn from(failure: KnowledgeFailure) -> Self {
        let key = failure.key();
        let message = failure.to_string();
        let api = match failure {
            KnowledgeFailure::NotFound => ApiError::not_found(message),
            KnowledgeFailure::Forbidden => ApiError::forbidden(message),
            KnowledgeFailure::RevisionConflict(conflict) => {
                let api = ApiError::conflict(message);
                match serde_json::to_string(&conflict) {
                    Ok(details) => api.with_details(details),
                    Err(error) => api.with_source(error),
                }
            },
            KnowledgeFailure::SlugTaken { .. } => ApiError::conflict(message),
            KnowledgeFailure::Input(_)
            | KnowledgeFailure::Property(_)
            | KnowledgeFailure::EmptyQuery
            | KnowledgeFailure::InvalidMove
            | KnowledgeFailure::AssetRefused(_) => ApiError::validation_error(message, Vec::new()),
            KnowledgeFailure::TooLarge { .. } => ApiError::payload_too_large(message),
            KnowledgeFailure::SearchUnavailable(cause) => {
                ApiError::service_unavailable("search is unavailable").with_source(cause)
            },
            KnowledgeFailure::AnswerUnavailable(cause) => {
                ApiError::service_unavailable("answers are unavailable").with_source(cause)
            },
            KnowledgeFailure::Unavailable(cause) => {
                ApiError::service_unavailable("the knowledge store is unavailable")
                    .with_source(cause)
            },
            KnowledgeFailure::Internal(cause) => {
                ApiError::internal("knowledge operation failed", cause)
            },
        };
        Self::from(api.with_error_key(key))
    }
}
