//! Where a failed sign-in action leaves the machine, and the ways out.
//!
//! A fault from discovery, a browser or passkey authorization, or a code
//! exchange is terminal: the step becomes `Failed` with the stage and the
//! fault, and the phase carries the fault. A fault from an action sent at the
//! wrong step (`OutOfStep`) or from a step no flow is running at leaves the
//! step where it was.
//!
//! `Retry` from a failed discovery discovers the same address again. A failed
//! authorization or exchange cannot be repeated as it was: the one-time code
//! is spent and the PKCE verifier with it, so `Retry` returns to where a fresh
//! code is obtained (`Pairing` after a pairing code, else `Options`).
//! `Cancel` from a failed step forgets the instance and returns to the
//! address.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::state::{SignInFault, SignInPath, SignInStage, SignInStep};
use super::{Flow, SignIn};
use crate::client::core::Phase;
use crate::client::session::Session;

impl SignIn {
    pub(super) fn failed(&self, fault: SignInFault) {
        self.cell.update(|state| {
            if let Some(at) = failed_stage(&state.step, &fault) {
                state.step = SignInStep::Failed {
                    at,
                    fault: fault.clone(),
                };
            }
            state.phase = Phase::Error(fault);
        });
    }

    pub(super) async fn retry(&self, flow: &mut Flow) -> Result<Option<Session>, SignInFault> {
        let SignInStep::Failed { at, .. } = self.state().step else {
            return Err(SignInFault::OutOfStep);
        };
        let step = match at {
            SignInStage::Discovering { address } => return self.discover(flow, &address).await,
            SignInStage::Exchanging {
                path: Some(SignInPath::PairingCode),
            } => SignInStep::Pairing,
            SignInStage::Authorizing { .. } | SignInStage::Exchanging { .. } => {
                SignInStep::Options {
                    paths: self.paths(),
                }
            },
        };
        if flow.discovered.is_none() {
            return Err(SignInFault::OutOfStep);
        }
        flow.pkce = None;
        flow.person = None;
        self.cell.update(|state| {
            state.step = step;
            state.phase = Phase::Content;
        });
        Ok(None)
    }

    pub(super) fn cancel(&self, flow: &mut Flow) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Failed { .. }) {
            return Err(SignInFault::OutOfStep);
        }
        flow.discovered = None;
        flow.pkce = None;
        flow.person = None;
        self.cell.update(|state| {
            state.step = SignInStep::EnterAddress;
            state.phase = Phase::Empty;
            state.instance = None;
        });
        Ok(None)
    }

    pub(super) fn back(&self, flow: &mut Flow) {
        flow.pkce = None;
        flow.person = None;
        let paths = self.paths();
        self.cell.update(|state| {
            state.step = match state.step {
                SignInStep::Browser { .. }
                | SignInStep::Passkey { .. }
                | SignInStep::Pairing
                | SignInStep::Exchanging { .. }
                | SignInStep::Failed {
                    at: SignInStage::Authorizing { .. } | SignInStage::Exchanging { .. },
                    ..
                } => SignInStep::Options { paths },
                SignInStep::EnterAddress
                | SignInStep::Discovering { .. }
                | SignInStep::BelowMinimumVersion { .. }
                | SignInStep::Options { .. }
                | SignInStep::SignedIn
                | SignInStep::Failed {
                    at: SignInStage::Discovering { .. },
                    ..
                } => SignInStep::EnterAddress,
            };
            state.phase = Phase::Content;
        });
    }
}

fn failed_stage(step: &SignInStep, fault: &SignInFault) -> Option<SignInStage> {
    if *fault == SignInFault::OutOfStep {
        return None;
    }
    match step {
        SignInStep::Discovering { address } => Some(SignInStage::Discovering {
            address: address.clone(),
        }),
        SignInStep::Browser { .. } => Some(SignInStage::Authorizing {
            path: SignInPath::Browser,
        }),
        SignInStep::Passkey { .. } => Some(SignInStage::Authorizing {
            path: SignInPath::Passkey,
        }),
        SignInStep::Options { .. } if matches!(fault, SignInFault::Passkey(_)) => {
            Some(SignInStage::Authorizing {
                path: SignInPath::Passkey,
            })
        },
        SignInStep::Exchanging { path } => Some(SignInStage::Exchanging { path: *path }),
        SignInStep::EnterAddress
        | SignInStep::BelowMinimumVersion { .. }
        | SignInStep::Options { .. }
        | SignInStep::Pairing
        | SignInStep::SignedIn
        | SignInStep::Failed { .. } => None,
    }
}
