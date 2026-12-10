//! [`SessionsHttpError`]: the session and approval routes' one mapping onto
//! the HTTP error envelope.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent_runs::sessions::SessionRuntimeError;
use systemprompt_agent_runs::{RemoteStartError, ScheduleError, SessionsError};
use systemprompt_extension::capability_error_response;
use systemprompt_extension::router::{ApiHttpError, IntoApiError};
use systemprompt_identifiers::AgentName;
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_models::api::{ApiError, LimitCount};
use systemprompt_models::sessions::{
    AGENT_NOT_AVAILABLE, APPROVAL_POLICY_DENIED, REMOTE_NODE_AT_LIMIT, REMOTE_NOT_RUNNING,
    REMOTE_OTHER_NODE, REMOTE_STATE_LOST, REMOTE_USER_AT_LIMIT, SESSION_ALLOW_UNAVAILABLE,
};

const APPROVAL_INPUT_CHANGED: &str = "approval_input_changed";
const PUBLISH_NOT_ADMITTED: &str = "publish_not_admitted";
const PUBLISH_ENDED: &str = "publish_ended";
const PUBLISH_GAP: &str = "publish_gap";
const PUBLISH_UNOPENED: &str = "publish_unopened";
const DEVICE_REQUIRED: &str = "device_required";
const SESSION_LIVE: &str = "session_live";
const CHILD_SESSION: &str = "child_session";
const DECISION_SEAL_UNAVAILABLE: &str = "decision_seal_unavailable";

#[derive(Debug, thiserror::Error)]
pub(crate) enum SessionsHttpError {
    #[error(transparent)]
    Sessions(#[from] SessionsError),
    #[error(transparent)]
    Remote(#[from] RemoteStartError),
    #[error(transparent)]
    Schedules(#[from] ScheduleError),
    #[error("an agent credential may not {0}")]
    AgentCredential(&'static str),
    #[error("only a verified device may publish a session or read its control")]
    NoDevice,
    #[error("schedules are not served by this composition")]
    SchedulesAbsent,
    #[error("agent {0} is not available to you")]
    AgentNotAvailable(AgentName),
    #[error("the caller's agent catalogue could not be resolved")]
    AgentCatalog(#[source] Box<dyn std::error::Error + Send + Sync>),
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
            Self::Sessions(error) => sessions_error(error),
            Self::Remote(error) => remote_error(error),
            Self::Schedules(error) => schedule_error(error),
            Self::AgentCredential(_) => ApiError::forbidden(self.to_string()),
            Self::NoDevice => ApiError::forbidden(self.to_string()).with_error_key(DEVICE_REQUIRED),
            Self::SchedulesAbsent => ApiError::not_found(self.to_string()),
            Self::AgentNotAvailable(_) => {
                ApiError::forbidden(self.to_string()).with_error_key(AGENT_NOT_AVAILABLE)
            },
            Self::AgentCatalog(source) => {
                ApiError::internal("The caller's agent catalogue could not be resolved", source)
            },
            Self::Http(error) => error.into_api_error(),
        }
    }
}

fn remote_error(error: RemoteStartError) -> ApiError {
    match error {
        RemoteStartError::Sessions(error) => sessions_error(error),
        RemoteStartError::ModeUnavailable(_) => ApiError::forbidden(error.to_string()),
        RemoteStartError::UserAtLimit { active, limit } => {
            ApiError::rate_limited(error.to_string())
                .with_error_key(REMOTE_USER_AT_LIMIT)
                .with_at_limit(LimitCount {
                    held: u64::try_from(active).unwrap_or(u64::MAX),
                    limit,
                })
        },
        RemoteStartError::NodeAtLimit { limit } => ApiError::rate_limited(error.to_string())
            .with_error_key(REMOTE_NODE_AT_LIMIT)
            .with_at_limit(LimitCount {
                held: u64::from(limit),
                limit,
            }),
        RemoteStartError::NotRunning => {
            ApiError::conflict(error.to_string()).with_error_key(REMOTE_NOT_RUNNING)
        },
        RemoteStartError::StateLost => {
            ApiError::conflict(error.to_string()).with_error_key(REMOTE_STATE_LOST)
        },
        RemoteStartError::OtherNode => {
            ApiError::service_unavailable("Another node keeps this session's state")
                .with_error_key(REMOTE_OTHER_NODE)
        },
        RemoteStartError::WorkspaceUnsupported
        | RemoteStartError::Choice(_)
        | RemoteStartError::InvalidCheckout { .. }
        | RemoteStartError::CheckoutFailed { .. }
        | RemoteStartError::CheckoutTimedOut { .. }
        | RemoteStartError::CheckoutTooLarge { .. } => ApiError::bad_request(error.to_string()),
        RemoteStartError::IsolationUnavailable { .. }
        | RemoteStartError::RuntimeUnavailable
        | RemoteStartError::GitTooOld { .. } => {
            ApiError::service_unavailable("The configured Remote isolation is not available")
        },
        other @ (RemoteStartError::Launch(_) | RemoteStartError::Io(_)) => {
            ApiError::internal("The Remote session did not start", other)
        },
    }
}

fn schedule_error(error: ScheduleError) -> ApiError {
    match error {
        ScheduleError::NotFound(_) => ApiError::not_found(error.to_string()),
        ScheduleError::InvalidName
        | ScheduleError::EmptyPrompt
        | ScheduleError::InvalidCadence { .. }
        | ScheduleError::InvalidTimeZone { .. }
        | ScheduleError::Choice(_)
        | ScheduleError::MalformedCursor(_)
        | ScheduleError::UnknownAgent(_) => ApiError::bad_request(error.to_string()),
        ScheduleError::AgentNotPermitted(_) => ApiError::forbidden(error.to_string()),
        ScheduleError::Remote(error) => remote_error(error),
        other => ApiError::internal("Schedule storage failed", other),
    }
}

fn sessions_error(error: SessionsError) -> ApiError {
    match error {
        SessionsError::SessionNotFound(_) | SessionsError::ApprovalNotFound(_) => {
            ApiError::not_found(error.to_string())
        },
        SessionsError::ApprovalPolicyDenied { .. } => {
            ApiError::forbidden(error.to_string()).with_error_key(APPROVAL_POLICY_DENIED)
        },
        SessionsError::ApprovalInputChanged(_) => {
            ApiError::forbidden(error.to_string()).with_error_key(APPROVAL_INPUT_CHANGED)
        },
        SessionsError::SessionAllowUnavailable(_) => {
            ApiError::validation_error(error.to_string(), Vec::new())
                .with_error_key(SESSION_ALLOW_UNAVAILABLE)
        },
        SessionsError::SessionLive(_) => {
            ApiError::conflict(error.to_string()).with_error_key(SESSION_LIVE)
        },
        SessionsError::PublishNotAdmitted => {
            ApiError::forbidden(error.to_string()).with_error_key(PUBLISH_NOT_ADMITTED)
        },
        SessionsError::ChildSession(_) => {
            ApiError::conflict(error.to_string()).with_error_key(CHILD_SESSION)
        },
        SessionsError::PublishEnded(_) => {
            ApiError::conflict(error.to_string()).with_error_key(PUBLISH_ENDED)
        },
        SessionsError::PublishGap { .. } => {
            ApiError::conflict(error.to_string()).with_error_key(PUBLISH_GAP)
        },
        SessionsError::PublishUnopened(_) => {
            ApiError::bad_request(error.to_string()).with_error_key(PUBLISH_UNOPENED)
        },
        SessionsError::ReservedEvent { .. }
        | SessionsError::InvalidTitle
        | SessionsError::CursorOutOfRange { .. }
        | SessionsError::MalformedCursor(_)
        | SessionsError::FilterValue { .. }
        | SessionsError::FilterLimit { .. }
        | SessionsError::UnknownFilter { .. } => ApiError::bad_request(error.to_string()),
        SessionsError::ApprovalHeldElsewhere(_)
        | SessionsError::SeqConflict { .. }
        | SessionsError::EngineChangesOverCap { .. }
        | SessionsError::DeviceReported(_)
        | SessionsError::MessageHeld(_) => ApiError::conflict(error.to_string()),
        SessionsError::Runtime(SessionRuntimeError::NotRunning(_)) => {
            ApiError::conflict(error.to_string()).with_error_key(REMOTE_NOT_RUNNING)
        },
        SessionsError::RuntimeUnavailable(_) | SessionsError::Runtime(_) => {
            ApiError::service_unavailable("The session runtime is not available")
        },
        SessionsError::DecisionSealUnavailable(_) => {
            tracing::error!(%error, "an allow cannot be sealed on this host");
            ApiError::service_unavailable("Approval decisions cannot be recorded on this host")
                .with_error_key(DECISION_SEAL_UNAVAILABLE)
        },
        other => ApiError::internal("Session storage failed", other),
    }
}

capability_error_response!(SessionsHttpError);
