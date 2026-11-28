//! [`SessionsHttpError`]: the session and approval routes' one mapping onto
//! the HTTP error envelope.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent_runs::SessionsError;
use systemprompt_extension::capability_error_response;
use systemprompt_extension::router::{ApiHttpError, IntoApiError};
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_models::api::ApiError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum SessionsHttpError {
    #[error(transparent)]
    Sessions(#[from] SessionsError),
    #[error("request refused by the API error model")]
    Http(ApiHttpError),
}

impl From<ApiHttpError> for SessionsHttpError {
    fn from(error: ApiHttpError) -> Self {
        Self::Http(error)
    }
}

impl From<IdValidationError> for SessionsHttpError {
    fn from(error: IdValidationError) -> Self {
        Self::Http(ApiHttpError::from(ApiError::from(error)))
    }
}

impl IntoApiError for SessionsHttpError {
    fn into_api_error(self) -> ApiError {
        match self {
            Self::Sessions(error) => match error {
                SessionsError::SessionNotFound(_) | SessionsError::ApprovalNotFound(_) => {
                    ApiError::not_found(error.to_string())
                },
                SessionsError::NotOwner(_) => ApiError::forbidden(error.to_string()),
                SessionsError::CursorOutOfRange { .. }
                | SessionsError::MalformedCursor(_)
                | SessionsError::FilterValue { .. }
                | SessionsError::FilterLimit { .. }
                | SessionsError::UnknownFilter { .. } => {
                    ApiError::bad_request(error.to_string())
                },
                SessionsError::SeqConflict { .. } | SessionsError::DeviceReported(_) => {
                    ApiError::conflict(error.to_string())
                },
                SessionsError::RuntimeUnavailable(_) | SessionsError::Runtime(_) => {
                    ApiError::service_unavailable("The session runtime is not available")
                },
                other => ApiError::internal("Session storage failed", other),
            },
            Self::Http(error) => error.into_api_error(),
        }
    }
}

capability_error_response!(SessionsHttpError);
