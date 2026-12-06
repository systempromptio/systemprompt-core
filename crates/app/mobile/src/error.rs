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

use systemprompt_client::{
    CertificateRefusal, ClientError, LimitRefusal, PhoneError, ProtocolFailure, TransportFailure,
    certificate_refusal,
};
use systemprompt_device::accounts::PersonCallError;
use systemprompt_device::client::CredentialError;
use uuid::Uuid;

use systemprompt_identifiers::PhoneFeatureId;

use crate::address::CleartextPolicyFault;
use crate::app::ManagedConfigFault;
use crate::features::FeatureFault;

/// What a native app can act on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("the address does not name an instance")]
    InvalidAddress,
    #[error("plain HTTP to this host is not allowed by the app's cleartext policy")]
    CleartextRefused,
    #[error("the app's cleartext policy cannot be applied")]
    CleartextPolicyInvalid { fault: CleartextPolicyFault },
    #[error("the instance's certificate was refused")]
    CertificateRefused { refusal: CertificateRefusal },
    #[error("the app version is not a semantic version")]
    InvalidAppVersion,
    #[error("the instance could not be reached")]
    Network,
    #[error("the instance does not offer this")]
    NotFound,
    #[error("the instance forbids this for the signed-in user")]
    Forbidden,
    #[error("the instance's policy does not let a person allow this held call")]
    PolicyDenied,
    #[error("the instance refused the request with status {status}")]
    Refused { status: u16 },
    #[error("refused by a limit")]
    LimitRefused { limit: Limit },
    #[error("this build is too old for the instance")]
    VersionTooOld,
    #[error("no one is signed in, or the instance no longer accepts the session")]
    NotSignedIn,
    #[error("this instance is already signed in; remove it before signing in to it again")]
    InstanceAlreadySignedIn,
    #[error("no person's session is held; sign in through the browser to act as the person")]
    PersonAbsent,
    #[error("signed in, but no manifest has been applied yet")]
    NotSynced,
    #[error("sign-in was refused")]
    SignInRefused { reason: SignInRefusal },
    #[error("the app is locked by the managing organisation")]
    ManagedLock,
    #[error("the managed configuration cannot be applied")]
    ManagedConfigurationInvalid { fault: ManagedConfigFault },
    #[error("the sealed credential opens only after the user proves presence")]
    UserPresenceRequired,
    #[error("the sealed credential is gone or no longer opens")]
    CredentialRejected,
    #[error("secure storage is unavailable")]
    SecureStorageUnavailable,
    #[error("the platform has not been initialised")]
    PlatformNotInitialised,
    #[error("this feature is not admitted in this build or by this instance")]
    FeatureNotAdmitted { feature: PhoneFeatureId },
    #[error("the instance refused the call")]
    Faulted { fault: FeatureFault },
    #[error("internal error {correlation_id}")]
    Internal { correlation_id: String },
}

/// The limit that refused a call.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Limit {
    AttachmentsDisabled,
    Attachment {
        mime: String,
        size: u64,
    },
    Instance {
        status: u16,
        error_key: Option<String>,
    },
}

/// Why a sign-in did not complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignInRefusal {
    Denied,
    Expired,
    KeyNotTrusted,
}

impl MobileError {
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
        if let ClientError::HttpError(source) = &error
            && let Some(refusal) = certificate_refusal(source)
        {
            return Self::CertificateRefused { refusal };
        }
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
            PhoneError::PolicyDenied => Self::PolicyDenied,
            PhoneError::NotFound(_) => Self::NotFound,
            PhoneError::LimitRefused(limit) => Self::LimitRefused {
                limit: Limit::from(limit),
            },
            PhoneError::BelowMinimumVersion => Self::VersionTooOld,
            PhoneError::Transport {
                kind: TransportFailure::Certificate { refusal },
                ..
            } => Self::CertificateRefused { refusal },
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

impl From<PersonCallError> for MobileError {
    fn from(error: PersonCallError) -> Self {
        match &error {
            PersonCallError::Absent
            | PersonCallError::Credential(CredentialError::SignedOut | CredentialError::Refused) => {
                Self::PersonAbsent
            },
            PersonCallError::Credential(CredentialError::Insecure) => {
                Self::SecureStorageUnavailable
            },
            PersonCallError::Credential(CredentialError::Mint(_)) | PersonCallError::Client(_) => {
                tracing::debug!(%error, "a person call was not answered");
                Self::Network
            },
            PersonCallError::NotPersonRoute => Self::internal(&error),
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
