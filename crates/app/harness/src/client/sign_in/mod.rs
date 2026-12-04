//! The sign-in machine.
//!
//! Enter an instance address, discover it, refuse a
//! build below the instance's minimum version with an update offer, honour
//! a managed configuration that locks the instance, and sign in by one of
//! three paths (browser with PKCE, passkey, pairing code).
//!
//! A completed sign-in seals the credential and hands over a [`Session`].
//!
//! Every path ends in a one-time code that the device's code exchange turns
//! into the personal access token the vault keeps; the session token is
//! minted from it. The machine produces what a platform sheet needs (the
//! browser URL, the passkey request) and consumes what it answers (the
//! redirect, the assertion).
//!
//! A refused code exchange says why: `CodeExpired` (issued, but expired or
//! already redeemed), `CodeRejected` (never issued) or `RateLimited` with
//! the instance's `Retry-After`. Any failed exchange returns to the step the
//! person acts from (`Pairing` to type the code again, `Options` after a
//! browser or passkey exchange) with the fault in the phase. A restore whose
//! kept credential the instance refuses forgets it and returns to `Options`
//! with `signed_out == CredentialRefused`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod discovery;
mod flows;
mod pkce;
pub mod platform;

mod state;
mod view;
use std::sync::Arc;

use systemprompt_device::client::SpClient;
use systemprompt_models::bridge::clients::DiscoveryClients;
use systemprompt_models::bridge::instance::{HostOffer, WindowStatus};
use systemprompt_models::devices::DevicePlatform;
use tokio::sync::Mutex;
use url::Url;

use crate::client::core::{Phase, StateCell};
use crate::client::session::{Session, SignOutReason};
use pkce::Pkce;
pub use platform::{
    CredentialVault, KeyPins, LockedTo, ManagedConfiguration, MemberPolicySource, MemoryPins,
    MemoryStore, PasskeyAuthority, PasskeyFailure, PasskeyRequest, PasskeyResponse, PinError,
    SealedStore, SealedVault, Unmanaged, VaultError,
};

const USER_AGENT: &str = "systemprompt-harness-client";

#[cfg(feature = "client-screens")]
pub(crate) use discovery::discover_facts;
pub use discovery::host_refusal;
use discovery::{discover, normalized, update_offer};
pub use state::{
    AppIdentity, InstanceFacts, SignInAction, SignInFault, SignInPath, SignInPlatform,
    SignInSettings, SignInState, SignInStep, UpdateOffer,
};
pub use systemprompt_screens::sign_in::{
    InstanceLabel, SignInFaultKind, SignInStepKind, SignInView,
};
pub use view::{fault_kind, step_kind};

struct Flow {
    discovered: Option<Discovered>,
    pkce: Option<Pkce>,
}

struct Discovered {
    facts: InstanceFacts,
    clients: DiscoveryClients,
    base: Url,
    device_link: Url,
    instance: SpClient,
}

/// The sign-in machine. See the module documentation.
#[derive(Clone)]
pub struct SignIn {
    cell: StateCell<SignInState>,
    platform: SignInPlatform,
    settings: SignInSettings,
    flow: Arc<Mutex<Flow>>,
    established: Option<Established>,
}

/// Called with a session the moment it is established, before the sign-in
/// announces `SignedIn`, so whoever is told can already read it.
pub type Established = Arc<dyn Fn(&Session) + Send + Sync>;

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("state", &self.cell.get())
            .finish_non_exhaustive()
    }
}

impl SignIn {
    #[must_use]
    pub fn new(platform: SignInPlatform, settings: SignInSettings) -> Self {
        let locked_instance = platform.managed.locked_instance();
        Self {
            cell: StateCell::new(SignInState {
                step: SignInStep::EnterAddress,
                phase: Phase::Empty,
                locked_instance,
                instance: None,
                signed_out: None,
            }),
            platform,
            settings,
            flow: Arc::new(Mutex::new(Flow {
                discovered: None,
                pkce: None,
            })),
            established: None,
        }
    }

    #[must_use]
    pub fn on_established(mut self, established: Established) -> Self {
        self.established = Some(established);
        self
    }

    #[must_use]
    pub fn state(&self) -> SignInState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<SignInState> {
        &self.cell
    }

    pub async fn act(&self, action: SignInAction) -> Option<Session> {
        let mut flow = self.flow.lock().await;
        let outcome = match action {
            SignInAction::EnterAddress(address) => self.discover(&mut flow, &address).await,
            SignInAction::Restore(address) => self.restore(&mut flow, &address).await,
            SignInAction::ChoosePath(path) => self.choose(&mut flow, path).await,
            SignInAction::BrowserRedirect(redirect) => self.redirected(&mut flow, &redirect).await,
            SignInAction::PasskeyAnswered(response) => self.passkey_answered(&flow, response).await,
            SignInAction::PairingCode(code) => self.paired(&flow, &code).await,
            SignInAction::Back => {
                self.back(&mut flow);
                Ok(None)
            },
        };
        drop(flow);
        match outcome {
            Ok(session) => session,
            Err(fault) => {
                self.cell.update(|state| state.phase = Phase::Error(fault));
                None
            },
        }
    }

    fn back(&self, flow: &mut Flow) {
        flow.pkce = None;
        let paths = self.paths();
        self.cell.update(|state| {
            state.step = match state.step {
                SignInStep::Browser { .. }
                | SignInStep::Passkey { .. }
                | SignInStep::Pairing
                | SignInStep::Exchanging { .. } => SignInStep::Options { paths },
                _ => SignInStep::EnterAddress,
            };
            state.phase = Phase::Content;
        });
    }

    fn paths(&self) -> Vec<SignInPath> {
        let mut paths = vec![SignInPath::Browser];
        if self.platform.passkeys.is_some() {
            paths.push(SignInPath::Passkey);
        }
        paths.push(SignInPath::PairingCode);
        paths
    }

    async fn discover(
        &self,
        flow: &mut Flow,
        address: &str,
    ) -> Result<Option<Session>, SignInFault> {
        let base = normalized(address)?;
        if let Some(locked) = &self.state().locked_instance
            && normalized(locked)? != base
        {
            return Err(SignInFault::Locked {
                instance: locked.clone(),
            });
        }
        self.cell.update(|state| {
            state.step = SignInStep::Discovering {
                address: base.to_string(),
            };
            state.phase = Phase::Waiting;
        });
        let claims = self.claims_host();
        let discovered = discover(&base, &self.settings.app.host, claims).await?;
        let facts = discovered.facts.clone();
        if claims && facts.host_offer == Some(HostOffer::Withheld) {
            // Why: an instance that does not serve this host is named here,
            // before any credential is asked for, not after a sign-in the
            // manifest would refuse anyway.
            self.cell.update(|state| state.instance = Some(facts));
            return Err(SignInFault::HostWithheld);
        }
        let step = self.admission_step(&discovered);
        flow.discovered = Some(discovered);
        flow.pkce = None;
        self.cell.update(|state| {
            state.step = step;
            state.phase = Phase::Content;
            state.instance = Some(facts);
        });
        Ok(None)
    }

    // Why: a phone signs in through the same machine; only a desktop app
    // presents its host, so only it reads the instance's offer for it.
    const fn claims_host(&self) -> bool {
        !matches!(
            self.settings.app.platform,
            DevicePlatform::Android | DevicePlatform::Ios
        )
    }

    fn admission_step(&self, discovered: &Discovered) -> SignInStep {
        let app = &self.settings.app;
        let facts = &discovered.facts;
        match facts.floors.status(app.platform, &app.version.to_string()) {
            WindowStatus::Below => SignInStep::BelowMinimumVersion {
                floor: facts
                    .floors
                    .floor(app.platform)
                    .cloned()
                    .unwrap_or_else(|| app.version.clone()),
                running: app.version.clone(),
                update: update_offer(&discovered.clients, app.platform, &facts.address),
            },
            WindowStatus::Within | WindowStatus::Unknown | WindowStatus::Above => {
                SignInStep::Options {
                    paths: self.paths(),
                }
            },
        }
    }

    async fn restore(
        &self,
        flow: &mut Flow,
        address: &str,
    ) -> Result<Option<Session>, SignInFault> {
        self.discover(flow, address).await?;
        if !matches!(self.state().step, SignInStep::Options { .. }) {
            return Ok(None);
        }
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        let pat = self
            .platform
            .vault
            .open(&discovered.facts.address)
            .map_err(SignInFault::Vault)?
            .ok_or(SignInFault::NothingKept)?;
        let established = self.establish(discovered, None, &pat).await;
        let paths = self.paths();
        match established {
            Ok(session) => Ok(Some(session)),
            Err(SignInFault::Refused) => {
                let forgotten = self.platform.vault.forget(&discovered.facts.address);
                self.cell.update(|state| {
                    state.step = SignInStep::Options { paths };
                    state.phase = Phase::Content;
                    state.signed_out = Some(SignOutReason::CredentialRefused);
                });
                forgotten.map(|()| None).map_err(SignInFault::Vault)
            },
            Err(fault) => {
                self.cell
                    .update(|state| state.step = SignInStep::Options { paths });
                Err(fault)
            },
        }
    }
}
