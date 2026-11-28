//! The sign-in machine's state as the app reads it, and the change callback
//! it arrives through.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_harness::client::core::Phase;
use systemprompt_harness::client::session::SignOutReason as MachineSignOutReason;
use systemprompt_harness::client::sign_in as machine;

/// One of the three ways to sign in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignInPath {
    Browser,
    Passkey,
    PairingCode,
}

/// Where a newer app is offered: the instance's own download on Android, the
/// publisher's link on iOS.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UpdateOffer {
    pub app_id: String,
    pub location: String,
}

/// The request the passkey sheet is shown with. Every byte field is
/// `base64url` without padding, as `WebAuthn` carries it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyRequest {
    pub relying_party: String,
    pub challenge: String,
    pub allow_credentials: Vec<String>,
}

/// What the passkey sheet answered, as `WebAuthn` carries it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyAssertion {
    pub raw_id: String,
    pub client_data_json: String,
    pub authenticator_data: String,
    pub signature: String,
    pub user_handle: Option<String>,
}

/// The step the sign-in is at.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SignInStep {
    EnterAddress,
    Discovering {
        address: String,
    },
    BelowMinimumVersion {
        floor: String,
        running: String,
        update: Option<UpdateOffer>,
    },
    Options {
        paths: Vec<SignInPath>,
    },
    Browser {
        url: String,
    },
    Passkey {
        request: PasskeyRequest,
    },
    Pairing,
    Exchanging {
        path: Option<SignInPath>,
    },
    SignedIn,
}

/// Why a passkey ceremony produced no sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PasskeyFailure {
    NotOffered,
    Refused,
    Unreachable,
}

/// Why the sealed credential could not be kept or opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum VaultFailure {
    Unavailable,
    Unreadable,
    Write,
}

/// Why the last sign-in action failed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SignInFault {
    UnusableAddress,
    NotAnInstance,
    Unreachable,
    Incompatible,
    Locked { instance: String },
    OutOfStep,
    ForeignRedirect,
    Refused,
    Passkey { failure: PasskeyFailure },
    Vault { failure: VaultFailure },
    NothingKept,
}

/// The phase of the sign-in: `Empty` before any address, `Waiting` while
/// discovering or exchanging, `Error` when the last action failed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SignInPhase {
    Loading,
    Empty,
    Content,
    Stale { since: SystemTime },
    Waiting,
    Error { fault: SignInFault },
}

/// Why the last session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignOutReason {
    UserSignedOut,
    CredentialRefused,
}

/// The attachments the instance accepts: the largest size in bytes and the
/// MIME types (a `type/*` entry admits the family).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AttachmentLimits {
    pub max_bytes: u64,
    pub allowed_types: Vec<String>,
}

/// The oldest app version the instance admits on each phone platform.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VersionFloors {
    pub ios: Option<String>,
    pub android: Option<String>,
}

/// What discovery learned about the instance.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InstanceFacts {
    pub address: String,
    pub display_name: Option<String>,
    pub sign_in_hint: Option<String>,
    pub attachments: Option<AttachmentLimits>,
    pub floors: VersionFloors,
}

/// The sign-in machine's state.
///
/// `locked_instance` is the address a managed configuration locks the app to;
/// `passkey_offered` is false when the instance offers no passkey ceremony, so
/// the app shows no passkey button.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInSnapshot {
    pub passkey_offered: bool,
    pub step: SignInStep,
    pub phase: SignInPhase,
    pub locked_instance: Option<String>,
    pub instance: Option<InstanceFacts>,
    pub signed_out: Option<SignOutReason>,
}

/// Receives every sign-in state, the current one first, on a runtime worker
/// thread. It hands the state to the UI thread and returns.
#[uniffi::export(with_foreign)]
pub trait SignInListener: Send + Sync {
    fn changed(&self, state: SignInSnapshot);
}

impl From<machine::SignInPath> for SignInPath {
    fn from(path: machine::SignInPath) -> Self {
        match path {
            machine::SignInPath::Browser => Self::Browser,
            machine::SignInPath::Passkey => Self::Passkey,
            machine::SignInPath::PairingCode => Self::PairingCode,
        }
    }
}

impl From<SignInPath> for machine::SignInPath {
    fn from(path: SignInPath) -> Self {
        match path {
            SignInPath::Browser => Self::Browser,
            SignInPath::Passkey => Self::Passkey,
            SignInPath::PairingCode => Self::PairingCode,
        }
    }
}

impl From<machine::PasskeyRequest> for PasskeyRequest {
    fn from(request: machine::PasskeyRequest) -> Self {
        Self {
            relying_party: request.relying_party,
            challenge: request.challenge,
            allow_credentials: request.allow_credentials,
        }
    }
}

// Why: lint-ok: field-copy-from — the harness type cannot carry the UniFFI
// derive, so the binding layer owns the exported record of the same fields.
impl From<PasskeyAssertion> for machine::PasskeyResponse {
    fn from(assertion: PasskeyAssertion) -> Self {
        Self {
            raw_id: assertion.raw_id,
            client_data_json: assertion.client_data_json,
            authenticator_data: assertion.authenticator_data,
            signature: assertion.signature,
            user_handle: assertion.user_handle,
        }
    }
}

impl From<machine::SignInStep> for SignInStep {
    fn from(step: machine::SignInStep) -> Self {
        match step {
            machine::SignInStep::EnterAddress => Self::EnterAddress,
            machine::SignInStep::Discovering { address } => Self::Discovering { address },
            machine::SignInStep::BelowMinimumVersion {
                floor,
                running,
                update,
            } => Self::BelowMinimumVersion {
                floor: floor.to_string(),
                running: running.to_string(),
                update: update.map(|offer| UpdateOffer {
                    app_id: offer.app_id,
                    location: offer.location,
                }),
            },
            machine::SignInStep::Options { paths } => Self::Options {
                paths: paths.into_iter().map(SignInPath::from).collect(),
            },
            machine::SignInStep::Browser { url } => Self::Browser { url: url.into() },
            machine::SignInStep::Passkey { request } => Self::Passkey {
                request: PasskeyRequest::from(request),
            },
            machine::SignInStep::Pairing => Self::Pairing,
            machine::SignInStep::Exchanging { path } => Self::Exchanging {
                path: path.map(SignInPath::from),
            },
            machine::SignInStep::SignedIn => Self::SignedIn,
        }
    }
}

impl From<machine::PasskeyFailure> for PasskeyFailure {
    fn from(failure: machine::PasskeyFailure) -> Self {
        match failure {
            machine::PasskeyFailure::NotOffered => Self::NotOffered,
            machine::PasskeyFailure::Refused => Self::Refused,
            machine::PasskeyFailure::Unreachable => Self::Unreachable,
        }
    }
}

impl From<machine::VaultError> for VaultFailure {
    fn from(error: machine::VaultError) -> Self {
        match error {
            machine::VaultError::Unavailable => Self::Unavailable,
            machine::VaultError::Unreadable => Self::Unreadable,
            machine::VaultError::Write => Self::Write,
        }
    }
}

impl From<machine::SignInFault> for SignInFault {
    fn from(fault: machine::SignInFault) -> Self {
        match fault {
            machine::SignInFault::UnusableAddress => Self::UnusableAddress,
            machine::SignInFault::NotAnInstance => Self::NotAnInstance,
            machine::SignInFault::Unreachable => Self::Unreachable,
            machine::SignInFault::Incompatible => Self::Incompatible,
            machine::SignInFault::Locked { instance } => Self::Locked { instance },
            machine::SignInFault::OutOfStep => Self::OutOfStep,
            machine::SignInFault::ForeignRedirect => Self::ForeignRedirect,
            machine::SignInFault::Refused => Self::Refused,
            machine::SignInFault::Passkey(failure) => Self::Passkey {
                failure: PasskeyFailure::from(failure),
            },
            machine::SignInFault::Vault(error) => Self::Vault {
                failure: VaultFailure::from(error),
            },
            machine::SignInFault::NothingKept => Self::NothingKept,
        }
    }
}

impl From<Phase<machine::SignInFault>> for SignInPhase {
    fn from(phase: Phase<machine::SignInFault>) -> Self {
        match phase {
            Phase::Loading => Self::Loading,
            Phase::Empty => Self::Empty,
            Phase::Content => Self::Content,
            Phase::Stale { since } => Self::Stale {
                since: SystemTime::from(since),
            },
            Phase::Waiting => Self::Waiting,
            Phase::Error(fault) => Self::Error {
                fault: SignInFault::from(fault),
            },
        }
    }
}

impl From<MachineSignOutReason> for SignOutReason {
    fn from(reason: MachineSignOutReason) -> Self {
        match reason {
            MachineSignOutReason::UserSignedOut => Self::UserSignedOut,
            MachineSignOutReason::CredentialRefused => Self::CredentialRefused,
        }
    }
}

impl From<&machine::InstanceFacts> for InstanceFacts {
    fn from(facts: &machine::InstanceFacts) -> Self {
        Self {
            address: facts.address.clone(),
            display_name: facts.display_name.clone(),
            sign_in_hint: facts.sign_in_hint.clone(),
            attachments: facts.attachments.as_ref().map(|limits| AttachmentLimits {
                max_bytes: limits.max_bytes,
                allowed_types: limits.allowed_types.clone(),
            }),
            floors: VersionFloors {
                ios: facts.floors.ios.as_ref().map(ToString::to_string),
                android: facts.floors.android.as_ref().map(ToString::to_string),
            },
        }
    }
}

impl SignInSnapshot {
    pub(crate) fn of(state: machine::SignInState, passkey_offered: bool) -> Self {
        Self {
            passkey_offered,
            step: SignInStep::from(state.step),
            phase: SignInPhase::from(state.phase),
            locked_instance: state.locked_instance,
            instance: state.instance.as_ref().map(InstanceFacts::from),
            signed_out: state.signed_out.map(SignOutReason::from),
        }
    }
}
