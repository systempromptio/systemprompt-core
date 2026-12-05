//! The sign-in state reduced to the plain `systemprompt_screens::sign_in`
//! view, so a surface that links no client crate draws it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_screens::sign_in::{InstanceLabel, SignInFaultKind, SignInStepKind, SignInView};

use super::state::{SignInFault, SignInState, SignInStep};

impl SignInState {
    #[must_use]
    pub fn view(&self) -> SignInView {
        SignInView {
            step: step_kind(&self.step),
            phase: self.phase.clone().map_fault(|fault| fault_kind(&fault)),
            locked_instance: self.locked_instance.clone(),
            instance: self.instance.as_ref().map(|facts| InstanceLabel {
                address: facts.address.clone(),
                display_name: facts.display_name.clone(),
            }),
        }
    }
}

#[must_use]
pub fn step_kind(step: &SignInStep) -> SignInStepKind {
    match step {
        SignInStep::EnterAddress => SignInStepKind::EnterAddress,
        SignInStep::Discovering { address } => SignInStepKind::Discovering {
            address: address.clone(),
        },
        SignInStep::BelowMinimumVersion { update, .. } => SignInStepKind::BelowMinimumVersion {
            update: update.clone(),
        },
        SignInStep::Options { paths } => SignInStepKind::Options {
            paths: paths.clone(),
        },
        SignInStep::Browser { .. } => SignInStepKind::Browser,
        SignInStep::Passkey { .. } => SignInStepKind::Passkey,
        SignInStep::Pairing => SignInStepKind::Pairing,
        SignInStep::Exchanging { path } => SignInStepKind::Exchanging { path: *path },
        SignInStep::SignedIn => SignInStepKind::SignedIn,
        SignInStep::Failed { at, fault } => SignInStepKind::Failed {
            at: at.clone(),
            fault: fault_kind(fault),
        },
    }
}

#[must_use]
pub fn fault_kind(fault: &SignInFault) -> SignInFaultKind {
    match fault {
        SignInFault::UnusableAddress => SignInFaultKind::UnusableAddress,
        SignInFault::NotAnInstance => SignInFaultKind::NotAnInstance,
        SignInFault::Unreachable => SignInFaultKind::Unreachable,
        SignInFault::Incompatible => SignInFaultKind::Incompatible,
        SignInFault::Locked { instance } => SignInFaultKind::Locked {
            instance: instance.clone(),
        },
        SignInFault::OutOfStep => SignInFaultKind::OutOfStep,
        SignInFault::ForeignRedirect => SignInFaultKind::ForeignRedirect,
        SignInFault::Refused => SignInFaultKind::Refused,
        SignInFault::CodeExpired => SignInFaultKind::CodeExpired,
        SignInFault::CodeRejected => SignInFaultKind::CodeRejected,
        SignInFault::RateLimited { retry_after } => SignInFaultKind::RateLimited {
            retry_after: *retry_after,
        },
        SignInFault::Passkey(_) => SignInFaultKind::Passkey,
        SignInFault::Vault(_) => SignInFaultKind::Vault,
        SignInFault::NothingKept => SignInFaultKind::NothingKept,
        SignInFault::Certificate(_) => SignInFaultKind::Certificate,
        SignInFault::HostWithheld => SignInFaultKind::HostWithheld,
        SignInFault::HostNotEnabledForUser => SignInFaultKind::HostNotEnabledForUser,
    }
}
