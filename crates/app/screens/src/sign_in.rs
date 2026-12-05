//! The sign-in flow as a view reads it.
//!
//! The step, the phase with a plain fault, and the instance found, with no URL,
//! version, passkey, vault or certificate type.
//! `systemprompt_harness::client::sign_in::SignInState` reduces itself to a
//! [`SignInView`] with `view()`; the machine and its platform stay there.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_models::session::phase::Phase;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SignInPath {
    Browser,
    Passkey,
    PairingCode,
}

/// Where a newer app is offered: the app id and the URL it is fetched from
/// (the instance's own download route on Android, the publisher's link on
/// iOS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub app_id: String,
    pub location: String,
}

/// The stage a sign-in failed at: discovering the instance, authorizing by a
/// path (the browser or passkey ceremony), or exchanging the one-time code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStage {
    Discovering { address: String },
    Authorizing { path: SignInPath },
    Exchanging { path: Option<SignInPath> },
}

/// The step the sign-in is at, without the browser URL or passkey request a
/// view never draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStepKind {
    EnterAddress,
    Discovering {
        address: String,
    },
    BelowMinimumVersion {
        update: Option<UpdateOffer>,
    },
    Options {
        paths: Vec<SignInPath>,
    },
    Browser,
    Passkey,
    Pairing,
    Exchanging {
        path: Option<SignInPath>,
    },
    SignedIn,
    Failed {
        at: SignInStage,
        fault: SignInFaultKind,
    },
}

/// Why the last sign-in action failed, as a view can state it.
///
/// `HostWithheld`: the instance does not serve this app's host, so no
/// account on it can sign one in. `HostNotEnabledForUser`: it serves the
/// host, but not for this account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInFaultKind {
    UnusableAddress,
    NotAnInstance,
    Unreachable,
    Incompatible,
    Locked { instance: String },
    OutOfStep,
    ForeignRedirect,
    Refused,
    CodeExpired,
    CodeRejected,
    RateLimited { retry_after: Option<Duration> },
    Passkey,
    Vault,
    NothingKept,
    Certificate,
    HostWithheld,
    HostNotEnabledForUser,
}

/// The instance discovery found: its address and the name it gives itself.
///
/// `name` is the name to show: the instance's own, else its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceLabel {
    pub address: String,
    pub display_name: Option<String>,
}

impl InstanceLabel {
    #[must_use]
    pub fn name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.address)
    }
}

/// The sign-in state a view draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInView {
    pub step: SignInStepKind,
    pub phase: Phase<SignInFaultKind>,
    pub locked_instance: Option<String>,
    pub instance: Option<InstanceLabel>,
}
