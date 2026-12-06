//! The sign-in surface over the harness sign-in machine: enter or restore an
//! instance address, refuse a build below the instance's minimum version,
//! honour a managed lock, and sign in by the browser with PKCE, a passkey or
//! a pairing code.
//!
//! Choosing the browser path opens the app's sheet through
//! [`BrowserLauncher`]; the app hands back only the redirect address. The
//! passkey path is not offered until an instance serves a passkey ceremony. The
//! one-time code, the personal access token and the session token stay in
//! Rust: the credential is sealed on the device and the signed-in session is
//! handed to the composition, which gives it out as `App::session`. It is
//! handed over before `SignedIn` is announced, so a listener told of that
//! step reads the session (and, once synced, `App::feature_admission`)
//! inside its own callback. A sign-in or restore to an instance the app
//! already holds a live session for, or that another sign-in is mid-step on,
//! is refused before anything is redeemed or opened, so its kept credential
//! is never overwritten: each step takes the instance's claim from the
//! composition's slot and keeps it until the step's work has finished (the
//! claim moves into that work, so a cancelled call releases it when the work
//! stops). An entered address is compared as discovery will hold it
//! (trimmed, parsed, without a trailing slash), and a later step by the
//! address discovery found.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod sheets;
mod state;

pub use sheets::BrowserLauncher;
pub use state::{
    AttachmentLimits, InstanceFacts, PasskeyFailure, PasskeyRequest, SignInFault, SignInListener,
    SignInPath, SignInPhase, SignInSnapshot, SignInStage, SignInStep, SignOutReason, UpdateOffer,
    VaultFailure, VersionFloors,
};

use std::fmt;
use std::sync::Arc;

use systemprompt_device::protocol::origin::DebugCleartextHosts;
use systemprompt_harness::client::sign_in as machine;
use url::Url;

use crate::address::refuse_cleartext;
use crate::app::{SignInClaim, SignedInSlot};
use crate::error::MobileError;
use crate::features::{self, FeatureWatch};
use crate::runtime;

/// One sign-in: its state, its change callback and its actions.
///
/// Every action reports its outcome in the state. An action itself fails
/// with exactly one of `CleartextRefused` (`enter_address`, `restore`: an
/// `http://` address the cleartext rule does not admit, refused before any
/// connection), `InvalidAddress` (`browser_redirect`: not an address),
/// `InstanceAlreadySignedIn` (the instance named or discovered is held by a
/// live session, remove it first, or another sign-in's step to it is in
/// flight) or `Internal` (the runtime is gone).
#[derive(uniffi::Object)]
pub struct SignIn {
    machine: machine::SignIn,
    browser: Arc<dyn BrowserLauncher>,
    passkey_offered: bool,
    cleartext: DebugCleartextHosts,
    default_instance: Option<String>,
    signed: Arc<SignedInSlot>,
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignIn")
            .field("machine", &self.machine)
            .finish_non_exhaustive()
    }
}

pub(crate) struct SignInParts {
    pub(crate) machine: machine::SignIn,
    pub(crate) browser: Arc<dyn BrowserLauncher>,
    pub(crate) passkey_offered: bool,
    pub(crate) cleartext: DebugCleartextHosts,
    pub(crate) default_instance: Option<String>,
    pub(crate) signed: Arc<SignedInSlot>,
}

impl SignIn {
    pub(crate) fn open(parts: SignInParts) -> Arc<Self> {
        Arc::new(Self {
            machine: parts.machine,
            browser: parts.browser,
            passkey_offered: parts.passkey_offered,
            cleartext: parts.cleartext,
            default_instance: parts.default_instance,
            signed: parts.signed,
        })
    }

    fn claim(&self, action: &machine::SignInAction) -> Result<Option<SignInClaim>, MobileError> {
        let address = match action {
            machine::SignInAction::EnterAddress(address)
            | machine::SignInAction::Restore(address) => instance_address(address),
            machine::SignInAction::ChoosePath(_)
            | machine::SignInAction::BrowserRedirect(_)
            | machine::SignInAction::PasskeyAnswered(_)
            | machine::SignInAction::PairingCode(_)
            | machine::SignInAction::Retry => {
                self.machine.state().instance.map(|facts| facts.address)
            },
            machine::SignInAction::Back | machine::SignInAction::Cancel => None,
        };
        address
            .map(|address| self.signed.claim(address))
            .transpose()
    }

    async fn act(&self, action: machine::SignInAction) -> Result<(), MobileError> {
        let claim = self.claim(&action)?;
        let machine = self.machine.clone();
        // Why: discard-ok: an established session was already held through
        // the machine's `on_established` hook, before `SignedIn` was announced.
        let _established = runtime::run(async move {
            let established = machine.act(action).await;
            drop(claim);
            Ok(established)
        })
        .await?;
        Ok(())
    }

    fn present(&self) {
        match self.machine.state().step {
            machine::SignInStep::Browser { url } => self.browser.open(url.into()),
            machine::SignInStep::EnterAddress
            | machine::SignInStep::Passkey { .. }
            | machine::SignInStep::Discovering { .. }
            | machine::SignInStep::BelowMinimumVersion { .. }
            | machine::SignInStep::Options { .. }
            | machine::SignInStep::Pairing
            | machine::SignInStep::Exchanging { .. }
            | machine::SignInStep::SignedIn
            | machine::SignInStep::Failed { .. } => {},
        }
    }
}

fn instance_address(address: &str) -> Option<String> {
    let url = Url::parse(address.trim().trim_end_matches('/')).ok()?;
    Some(url.as_str().trim_end_matches('/').to_owned())
}

#[uniffi::export]
impl SignIn {
    #[must_use]
    pub fn state(&self) -> SignInSnapshot {
        SignInSnapshot::of(
            self.machine.state(),
            self.passkey_offered,
            self.default_instance.clone(),
        )
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn SignInListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        let passkey_offered = self.passkey_offered;
        let default_instance = self.default_instance.clone();
        features::watch(
            self.machine.cell().clone(),
            move |state| {
                SignInSnapshot::of(state.clone(), passkey_offered, default_instance.clone())
            },
            move |state| listener.changed(state),
        )
        .await
    }

    pub async fn enter_address(&self, address: String) -> Result<(), MobileError> {
        refuse_cleartext(&self.cleartext, &address)?;
        self.act(machine::SignInAction::EnterAddress(address)).await
    }

    pub async fn restore(&self, address: String) -> Result<(), MobileError> {
        refuse_cleartext(&self.cleartext, &address)?;
        self.act(machine::SignInAction::Restore(address)).await
    }

    pub async fn choose_path(&self, path: SignInPath) -> Result<(), MobileError> {
        self.act(machine::SignInAction::ChoosePath(path.into()))
            .await?;
        self.present();
        Ok(())
    }

    pub async fn browser_redirect(&self, redirect: String) -> Result<(), MobileError> {
        let redirect = Url::parse(&redirect).map_err(|_unreadable| MobileError::InvalidAddress)?;
        self.act(machine::SignInAction::BrowserRedirect(redirect))
            .await
    }

    pub async fn pairing_code(&self, code: String) -> Result<(), MobileError> {
        self.act(machine::SignInAction::PairingCode(code)).await
    }

    pub async fn back(&self) -> Result<(), MobileError> {
        self.act(machine::SignInAction::Back).await
    }

    pub async fn retry(&self) -> Result<(), MobileError> {
        self.act(machine::SignInAction::Retry).await
    }

    pub async fn cancel(&self) -> Result<(), MobileError> {
        self.act(machine::SignInAction::Cancel).await
    }
}
