//! [`MobileError`], the one error type that crosses the binding boundary.
//!
//! No variant, field, `Display` or `Debug` carries a token, a credential, a
//! key or an address with a secret in it. A refusal keeps the status and the
//! instance's `error_key`, never its free text; an internal failure carries a
//! correlation id that names the logged cause, and the cause stays on the
//! Rust side.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::{ClientError, LimitRefusal, PhoneError, ProtocolFailure};
use uuid::Uuid;

use crate::app::Feature;

/// What a native app can act on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("the address does not name an instance")]
    InvalidAddress,
    #[error("the app version is not a semantic version")]
    InvalidAppVersion,
    #[error("the instance could not be reached")]
    Network,
    #[error("the instance does not offer this")]
    NotFound,
    #[error("the instance forbids this for the signed-in user")]
    Forbidden,
    #[error("the instance refused the request with status {status}")]
    Refused { status: u16 },
    #[error("refused by a limit")]
    LimitRefused { limit: Limit },
    #[error("this build is too old for the instance")]
    VersionTooOld,
    #[error("no one is signed in, or the instance no longer accepts the session")]
    NotSignedIn,
    #[error("sign-in was refused")]
    SignInRefused { reason: SignInRefusal },
    #[error("the app is locked by the managing organisation")]
    ManagedLock,
    #[error("the sealed credential opens only after the user proves presence")]
    UserPresenceRequired,
    #[error("the sealed credential is gone or no longer opens")]
    CredentialRejected,
    #[error("secure storage is unavailable")]
    SecureStorageUnavailable,
    #[error("the platform has not been initialised")]
    PlatformNotInitialised,
    #[error("this feature is not admitted in this build or by this instance")]
    FeatureNotAdmitted { feature: Feature },
    #[error("internal error {correlation_id}")]
    Internal { correlation_id: String },
}

/// The limit that refused a call.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Limit {
    /// The instance accepts no attachments.
    AttachmentsDisabled,
    /// An attachment of this type and size is outside the instance's limits.
    Attachment { mime: String, size: u64 },
    /// The instance refused the request as over one of its limits.
    Instance {
        status: u16,
        error_key: Option<String>,
    },
}

/// Why a sign-in did not complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignInRefusal {
    /// The person or the instance declined.
    Denied,
    /// The code, link or ceremony expired before it was completed.
    Expired,
    /// The instance's signing key is not the one this app trusts.
    KeyNotTrusted,
}

impl MobileError {
    /// An internal failure: logs `cause` under a fresh correlation id.
    pub fn internal(cause: &dyn std::error::Error) -> Self {
        let correlation_id = Uuid::new_v4().to_string();
        tracing::error!(%correlation_id, error = %cause, "mobile binding call failed");
        Self::Internal { correlation_id }
    }

    pub(crate) fn runtime_unavailable() -> Self {
        let correlation_id = Uuid::new_v4().to_string();
        tracing::error!(%correlation_id, "the mobile runtime is unavailable");
        Self::Internal { correlation_id }
    }

    const fn from_status(status: u16) -> Self {
        match status {
            404 => Self::NotFound,
            _ => Self::Refused { status },
        }
    }
}

impl From<ClientError> for MobileError {
    fn from(error: ClientError) -> Self {
        match &error {
            ClientError::HttpError(source) if source.is_decode() || source.is_builder() => {
                Self::internal(&error)
            },
            ClientError::Timeout | ClientError::HttpError(_) => Self::Network,
            ClientError::ApiError { status, .. }
            | ClientError::UnreadableErrorBody { status, .. } => Self::from_status(*status),
            ClientError::JsonError(_)
            | ClientError::AuthError { .. }
            | ClientError::StreamEndedWithoutExitCode
            | ClientError::UndecodableEvent(_)
            | ClientError::Io(_) => Self::internal(&error),
        }
    }
}

impl From<PhoneError> for MobileError {
    fn from(error: PhoneError) -> Self {
        match error {
            PhoneError::Unauthorised => Self::NotSignedIn,
            PhoneError::Forbidden(_) => Self::Forbidden,
            PhoneError::NotFound(_) => Self::NotFound,
            PhoneError::LimitRefused(limit) => Self::LimitRefused {
                limit: Limit::from(limit),
            },
            PhoneError::BelowMinimumVersion => Self::VersionTooOld,
            PhoneError::Transport { kind, .. } => {
                tracing::debug!(%kind, "a phone client call failed in transport");
                Self::Network
            },
            PhoneError::Protocol(ProtocolFailure::UnexpectedStatus(refusal)) => Self::Refused {
                status: refusal.status,
            },
            PhoneError::Protocol(failure) => Self::internal(&failure),
        }
    }
}

impl From<LimitRefusal> for Limit {
    fn from(refusal: LimitRefusal) -> Self {
        match refusal {
            LimitRefusal::AttachmentsDisabled => Self::AttachmentsDisabled,
            LimitRefusal::Attachment { mime, size, .. } => Self::Attachment { mime, size },
            LimitRefusal::Instance(refusal) => Self::Instance {
                status: refusal.status,
                error_key: refusal.error_key,
            },
        }
    }
}

#[cfg(not(target_os = "ios"))]
impl From<systemprompt_device::secure::SecureError> for MobileError {
    fn from(error: systemprompt_device::secure::SecureError) -> Self {
        use systemprompt_device::secure::SecureError;
        match error {
            SecureError::UserPresenceRequired => Self::UserPresenceRequired,
            SecureError::Rejected { .. } | SecureError::Empty | SecureError::NotUtf8 => {
                Self::CredentialRejected
            },
            SecureError::Unavailable { .. } | SecureError::Unsupported => {
                Self::SecureStorageUnavailable
            },
            other => Self::internal(&other),
        }
    }
}

#[cfg(target_os = "android")]
impl From<systemprompt_device::platform::android::InitialiseError> for MobileError {
    fn from(error: systemprompt_device::platform::android::InitialiseError) -> Self {
        tracing::error!(%error, "the Android platform failed to initialise");
        Self::PlatformNotInitialised
    }
}
