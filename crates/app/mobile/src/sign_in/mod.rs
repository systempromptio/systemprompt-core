//! The sign-in surface over the harness sign-in machine: enter or restore an
//! instance address, refuse a build below the instance's minimum version,
//! honour a managed lock, and sign in by the browser with PKCE, a passkey or
//! a pairing code.
//!
//! Choosing the browser or passkey path opens the app's sheet through
//! [`BrowserLauncher`] or [`PasskeyProvider`]; the app hands back only what
//! the sheet answered (the redirect address, the `WebAuthn` assertion). The
//! one-time code, the personal access token and the session token stay in
//! Rust: the credential is sealed on the device and the signed-in session is
//! handed to the composition, which gives it out as `App::session`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod sheets;
mod state;

pub use sheets::{BrowserLauncher, PasskeyProvider};
pub use state::{
    AttachmentLimits, InstanceFacts, PasskeyAssertion, PasskeyFailure, PasskeyRequest, SignInFault,
    SignInListener, SignInPath, SignInPhase, SignInSnapshot, SignInStep, SignOutReason,
    UpdateOffer, VaultFailure, VersionFloors,
};

use std::fmt;
use std::sync::Arc;

use systemprompt_harness::client::sign_in as machine;
use url::Url;

use crate::app::{SignedIn, SignedInSlot};
use crate::appearance::Branding;
use crate::error::MobileError;
use crate::features::FeatureWatch;
use crate::runtime;

/// One sign-in: its state, its change callback and its actions. Every action
/// reports its outcome in the state; an action fails only when the address
/// the app passed cannot be read or the runtime is gone.
#[derive(uniffi::Object)]
pub struct SignIn {
    machine: machine::SignIn,
    browser: Arc<dyn BrowserLauncher>,
    passkeys: Option<Arc<dyn PasskeyProvider>>,
    passkey_offered: bool,
    branding: Arc<Branding>,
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
    pub(crate) passkeys: Option<Arc<dyn PasskeyProvider>>,
    pub(crate) passkey_offered: bool,
    pub(crate) branding: Arc<Branding>,
    pub(crate) signed: Arc<SignedInSlot>,
}

impl SignIn {
    pub(crate) fn open(parts: SignInParts) -> Arc<Self> {
        Arc::new(Self {
            machine: parts.machine,
            browser: parts.browser,
            passkeys: parts.passkeys,
            passkey_offered: parts.passkey_offered,
            branding: parts.branding,
            signed: parts.signed,
        })
    }

    async fn act(&self, action: machine::SignInAction) -> Result<(), MobileError> {
        let machine = self.machine.clone();
        let session = runtime::run(async move { Ok(machine.act(action).await) }).await?;
        if let Some(session) = session {
            self.signed
                .hold(Arc::new(SignedIn::new(session, Arc::clone(&self.branding))));
        }
        Ok(())
    }

    fn present(&self) {
        match self.machine.state().step {
            machine::SignInStep::Browser { url } => self.browser.open(url.into()),
            machine::SignInStep::Passkey { request } => {
                if let Some(passkeys) = &self.passkeys {
                    passkeys.present(PasskeyRequest::from(request));
                }
            },
            machine::SignInStep::EnterAddress
            | machine::SignInStep::Discovering { .. }
            | machine::SignInStep::BelowMinimumVersion { .. }
            | machine::SignInStep::Options { .. }
            | machine::SignInStep::Pairing
            | machine::SignInStep::Exchanging { .. }
            | machine::SignInStep::SignedIn => {},
        }
    }
}

#[uniffi::export]
impl SignIn {
    #[must_use]
    pub fn state(&self) -> SignInSnapshot {
        SignInSnapshot::of(self.machine.state(), self.passkey_offered)
    }

    pub fn watch(&self, listener: Arc<dyn SignInListener>) -> Arc<FeatureWatch> {
        let passkey_offered = self.passkey_offered;
        FeatureWatch::hold(self.machine.cell().on_change(move |state| {
            listener.changed(SignInSnapshot::of(state.clone(), passkey_offered));
        }))
    }

    pub async fn enter_address(&self, address: String) -> Result<(), MobileError> {
        self.act(machine::SignInAction::EnterAddress(address)).await
    }

    pub async fn restore(&self, address: String) -> Result<(), MobileError> {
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

    pub async fn passkey_answered(&self, assertion: PasskeyAssertion) -> Result<(), MobileError> {
        self.act(machine::SignInAction::PasskeyAnswered(assertion.into()))
            .await
    }

    pub async fn pairing_code(&self, code: String) -> Result<(), MobileError> {
        self.act(machine::SignInAction::PairingCode(code)).await
    }

    pub async fn back(&self) -> Result<(), MobileError> {
        self.act(machine::SignInAction::Back).await
    }
}
