//! The harness sign-in machine's values as the app reads them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use super::{
    AttachmentLimits, InstanceFacts, PasskeyFailure, PasskeyRequest, SignInFault, SignInPath,
    SignInPhase, SignInStage, SignInStep, SignOutReason, UpdateOffer, VaultFailure, VersionFloors,
};
use systemprompt_harness::client::core::Phase;
use systemprompt_harness::client::session::SignOutReason as MachineSignOutReason;
use systemprompt_harness::client::sign_in as machine;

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
            machine::SignInStep::Failed { at, fault } => Self::Failed {
                at: SignInStage::from(at),
                fault: SignInFault::from(fault),
            },
        }
    }
}

impl From<machine::SignInStage> for SignInStage {
    fn from(stage: machine::SignInStage) -> Self {
        match stage {
            machine::SignInStage::Discovering { address } => Self::Discovering { address },
            machine::SignInStage::Authorizing { path } => Self::Authorizing {
                path: SignInPath::from(path),
            },
            machine::SignInStage::Exchanging { path } => Self::Exchanging {
                path: path.map(SignInPath::from),
            },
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
            machine::SignInFault::CodeExpired => Self::CodeExpired,
            machine::SignInFault::CodeRejected => Self::CodeRejected,
            machine::SignInFault::RateLimited { retry_after } => Self::RateLimited {
                retry_after_secs: retry_after.map(|wait| wait.as_secs()),
            },
            machine::SignInFault::Passkey(failure) => Self::Passkey {
                failure: PasskeyFailure::from(failure),
            },
            machine::SignInFault::Vault(error) => Self::Vault {
                failure: VaultFailure::from(error),
            },
            machine::SignInFault::NothingKept => Self::NothingKept,
            machine::SignInFault::Certificate(refusal) => Self::CertificateRefused { refusal },
            // Why: a phone names no host, so the instance never refuses it
            // as a host it withholds; were it to, the phone reads a plain
            // refusal.
            machine::SignInFault::Refused
            | machine::SignInFault::HostWithheld
            | machine::SignInFault::HostNotEnabledForUser => Self::Refused,
        }
    }
}

impl From<Phase<machine::SignInFault>> for SignInPhase {
    fn from(phase: Phase<machine::SignInFault>) -> Self {
        match phase {
            Phase::Loading => Self::Loading,
            Phase::Empty => Self::Empty,
            Phase::Content => Self::Content,
            Phase::Stale { since, fault } => Self::Stale {
                since: SystemTime::from(since),
                fault: SignInFault::from(fault),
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
