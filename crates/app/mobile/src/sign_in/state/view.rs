//! The app's sign-in snapshot as the shared sign-in view reads it, so a phone
//! shell draws the steps from the one fold the desktop uses.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::core::Phase;
use systemprompt_harness::client::sign_in::{
    self as machine, InstanceLabel, SignInFaultKind, SignInStepKind, SignInView,
};

use super::{SignInFault, SignInPhase, SignInSnapshot, SignInStage, SignInStep};

impl From<&SignInSnapshot> for SignInView {
    fn from(snapshot: &SignInSnapshot) -> Self {
        Self {
            step: step_view(&snapshot.step),
            phase: phase_view(&snapshot.phase),
            locked_instance: snapshot.locked_instance.clone(),
            instance: snapshot.instance.as_ref().map(|facts| InstanceLabel {
                address: facts.address.clone(),
                display_name: facts.display_name.clone(),
            }),
        }
    }
}

fn step_view(step: &SignInStep) -> SignInStepKind {
    match step {
        SignInStep::EnterAddress => SignInStepKind::EnterAddress,
        SignInStep::Discovering { address } => SignInStepKind::Discovering {
            address: address.clone(),
        },
        SignInStep::BelowMinimumVersion { update, .. } => SignInStepKind::BelowMinimumVersion {
            update: update.as_ref().map(|offer| machine::UpdateOffer {
                app_id: offer.app_id.clone(),
                location: offer.location.clone(),
            }),
        },
        SignInStep::Options { paths } => SignInStepKind::Options {
            paths: paths
                .iter()
                .copied()
                .map(machine::SignInPath::from)
                .collect(),
        },
        SignInStep::Browser { .. } => SignInStepKind::Browser,
        SignInStep::Passkey { .. } => SignInStepKind::Passkey,
        SignInStep::Pairing => SignInStepKind::Pairing,
        SignInStep::Exchanging { path } => SignInStepKind::Exchanging {
            path: path.map(machine::SignInPath::from),
        },
        SignInStep::SignedIn => SignInStepKind::SignedIn,
        SignInStep::Failed { at, fault } => SignInStepKind::Failed {
            at: stage_view(at),
            fault: fault_view(fault),
        },
    }
}

fn stage_view(stage: &SignInStage) -> machine::SignInStage {
    match stage {
        SignInStage::Discovering { address } => machine::SignInStage::Discovering {
            address: address.clone(),
        },
        SignInStage::Authorizing { path } => machine::SignInStage::Authorizing {
            path: machine::SignInPath::from(*path),
        },
        SignInStage::Exchanging { path } => machine::SignInStage::Exchanging {
            path: path.map(machine::SignInPath::from),
        },
    }
}

fn phase_view(phase: &SignInPhase) -> Phase<SignInFaultKind> {
    match phase {
        SignInPhase::Loading => Phase::Loading,
        SignInPhase::Empty => Phase::Empty,
        SignInPhase::Content => Phase::Content,
        SignInPhase::Stale { since, fault } => Phase::Stale {
            since: DateTime::<Utc>::from(*since),
            fault: fault_view(fault),
        },
        SignInPhase::Waiting => Phase::Waiting,
        SignInPhase::Error { fault } => Phase::Error(fault_view(fault)),
    }
}

fn fault_view(fault: &SignInFault) -> SignInFaultKind {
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
        SignInFault::RateLimited { retry_after_secs } => SignInFaultKind::RateLimited {
            retry_after: retry_after_secs.map(Duration::from_secs),
        },
        SignInFault::Passkey { .. } => SignInFaultKind::Passkey,
        SignInFault::Vault { .. } => SignInFaultKind::Vault,
        SignInFault::NothingKept => SignInFaultKind::NothingKept,
        SignInFault::CertificateRefused { .. } => SignInFaultKind::Certificate,
    }
}
