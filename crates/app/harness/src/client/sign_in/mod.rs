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

mod pkce;
pub mod platform;

use std::sync::Arc;
use std::time::Duration;

use systemprompt_client::{StreamPolicy, SystempromptClient};
use systemprompt_device::client::{ClientError, HttpClient, Incompatibility, SpClient};
use systemprompt_device::protocol::{OneTimeCode, Pat};
use systemprompt_identifiers::SessionToken;
use systemprompt_models::bridge::clients::{
    AttachmentLimits, ClientVersionFloors, DiscoveryClients,
};
use systemprompt_models::bridge::gateway::EXCHANGE_CODE_EXPIRED;
use systemprompt_models::bridge::instance::{BridgeDiscovery, DISCOVERY_CONTRACT, WindowStatus};
use systemprompt_models::devices::DevicePlatform;
use tokio::sync::Mutex;
use url::Url;

use crate::client::core::{Clock, Lifecycle, Phase, StateCell};
use crate::client::session::{Session, SessionParts, SignOutReason};
use pkce::Pkce;
pub use platform::{
    CredentialVault, KeyPins, LockedTo, ManagedConfiguration, MemberPolicySource, MemoryPins,
    MemoryStore, PasskeyAuthority, PasskeyFailure, PasskeyRequest, PasskeyResponse, PinError,
    SealedStore, SealedVault, Unmanaged, VaultError,
};

const USER_AGENT: &str = "systemprompt-harness-client";

/// The app as the instance's version floor judges it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIdentity {
    pub platform: DevicePlatform,
    pub version: semver::Version,
    pub device_name: Option<String>,
    pub device_fingerprint: Option<String>,
}

/// The capabilities the binding layer supplies.
#[derive(Debug, Clone)]
pub struct SignInPlatform {
    pub vault: Arc<dyn CredentialVault>,
    pub pins: Arc<dyn KeyPins>,
    pub managed: Arc<dyn ManagedConfiguration>,
    pub passkeys: Option<Arc<dyn PasskeyAuthority>>,
    pub policy: Arc<dyn MemberPolicySource>,
    pub clock: Arc<dyn Clock>,
    pub lifecycle: Lifecycle,
}

/// How this app signs in: who it is, the redirect a browser sign-in returns
/// to, and the reconnect policy every session stream is followed with.
#[derive(Debug, Clone)]
pub struct SignInSettings {
    pub app: AppIdentity,
    pub redirect: Url,
    pub stream_policy: StreamPolicy,
}

/// What discovery learned about the instance. No credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceFacts {
    pub address: String,
    pub display_name: Option<String>,
    pub sign_in_hint: Option<String>,
    pub attachments: Option<AttachmentLimits>,
    pub floors: ClientVersionFloors,
}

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

/// The step the sign-in is at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStep {
    EnterAddress,
    Discovering {
        address: String,
    },
    BelowMinimumVersion {
        floor: semver::Version,
        running: semver::Version,
        update: Option<UpdateOffer>,
    },
    Options {
        paths: Vec<SignInPath>,
    },
    Browser {
        url: Url,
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

/// Why the last sign-in action failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInFault {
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
    Passkey(PasskeyFailure),
    Vault(VaultError),
    NothingKept,
    Certificate(systemprompt_client::CertificateRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInState {
    pub step: SignInStep,
    pub phase: Phase<SignInFault>,
    pub locked_instance: Option<String>,
    pub instance: Option<InstanceFacts>,
    pub signed_out: Option<SignOutReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInAction {
    EnterAddress(String),
    Restore(String),
    ChoosePath(SignInPath),
    BrowserRedirect(Url),
    PasskeyAnswered(PasskeyResponse),
    PairingCode(String),
    Back,
}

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

    /// Hands every session this sign-in establishes to `established` before
    /// the `SignedIn` step is announced.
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
        let discovered = discover(&base).await?;
        let facts = discovered.facts.clone();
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

    async fn choose(
        &self,
        flow: &mut Flow,
        path: SignInPath,
    ) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Options { .. }) || !self.paths().contains(&path)
        {
            return Err(SignInFault::OutOfStep);
        }
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        let step = match path {
            SignInPath::Browser => {
                let pkce = Pkce::generate();
                let mut url = discovered.device_link.clone();
                url.set_query(None);
                url.query_pairs_mut()
                    .append_pair("redirect", self.settings.redirect.as_str())
                    .append_pair("state", &pkce.state)
                    .append_pair("code_challenge", &pkce.challenge())
                    .append_pair("code_challenge_method", "S256");
                flow.pkce = Some(pkce);
                SignInStep::Browser { url }
            },
            SignInPath::Passkey => {
                let authority = self
                    .platform
                    .passkeys
                    .as_ref()
                    .ok_or(SignInFault::Passkey(PasskeyFailure::NotOffered))?;
                self.cell.update(|state| state.phase = Phase::Waiting);
                let request = authority
                    .begin(&discovered.base)
                    .await
                    .map_err(SignInFault::Passkey)?;
                SignInStep::Passkey { request }
            },
            SignInPath::PairingCode => SignInStep::Pairing,
        };
        self.cell.update(|state| {
            state.step = step;
            state.phase = Phase::Content;
        });
        Ok(None)
    }

    async fn redirected(
        &self,
        flow: &mut Flow,
        redirect: &Url,
    ) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Browser { .. }) {
            return Err(SignInFault::OutOfStep);
        }
        let expected = flow.pkce.as_ref().ok_or(SignInFault::OutOfStep)?;
        let returned = |name: &str| {
            redirect
                .query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        let same_target = redirect.origin() == self.settings.redirect.origin()
            && redirect.path() == self.settings.redirect.path();
        let state_matches = returned("state").is_none_or(|state| state == expected.state);
        let code = returned("code")
            .filter(|_| same_target && state_matches)
            .ok_or(SignInFault::ForeignRedirect)?;
        flow.pkce = None;
        self.exchange(flow, SignInPath::Browser, &code).await
    }

    async fn passkey_answered(
        &self,
        flow: &Flow,
        response: PasskeyResponse,
    ) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Passkey { .. }) {
            return Err(SignInFault::OutOfStep);
        }
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        let authority = self
            .platform
            .passkeys
            .as_ref()
            .ok_or(SignInFault::Passkey(PasskeyFailure::NotOffered))?;
        self.cell.update(|state| state.phase = Phase::Waiting);
        let code = authority
            .complete(&discovered.base, response)
            .await
            .map_err(SignInFault::Passkey)?;
        self.exchange(flow, SignInPath::Passkey, &code).await
    }

    async fn paired(&self, flow: &Flow, code: &str) -> Result<Option<Session>, SignInFault> {
        if self.state().step != SignInStep::Pairing {
            return Err(SignInFault::OutOfStep);
        }
        self.exchange(flow, SignInPath::PairingCode, code.trim())
            .await
    }

    async fn exchange(
        &self,
        flow: &Flow,
        path: SignInPath,
        code: &str,
    ) -> Result<Option<Session>, SignInFault> {
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        let redeemed = self.redeem(discovered, path, code).await;
        if redeemed.is_err() {
            let step = match path {
                SignInPath::PairingCode => SignInStep::Pairing,
                SignInPath::Browser | SignInPath::Passkey => SignInStep::Options {
                    paths: self.paths(),
                },
            };
            self.cell.update(|state| state.step = step);
        }
        redeemed
    }

    async fn redeem(
        &self,
        discovered: &Discovered,
        path: SignInPath,
        code: &str,
    ) -> Result<Option<Session>, SignInFault> {
        self.cell.update(|state| {
            state.step = SignInStep::Exchanging { path: Some(path) };
            state.phase = Phase::Waiting;
        });
        let code = OneTimeCode::new(code).map_err(|_empty| SignInFault::ForeignRedirect)?;
        let pat = discovered
            .instance
            .exchange_code(&code, self.settings.app.device_name.as_deref())
            .await
            .map_err(|error| exchange_fault(&error))?;
        self.platform
            .vault
            .keep(&discovered.facts.address, &pat)
            .map_err(SignInFault::Vault)?;
        self.establish(discovered, Some(path), &pat).await.map(Some)
    }

    async fn establish(
        &self,
        discovered: &Discovered,
        path: Option<SignInPath>,
        pat: &Pat,
    ) -> Result<Session, SignInFault> {
        self.cell.update(|state| {
            state.step = SignInStep::Exchanging { path };
            state.phase = Phase::Waiting;
        });
        let minted = discovered
            .instance
            .mint_session(pat, None)
            .await
            .map_err(|error| fault_of(&error))?;
        let mut phone = systemprompt_client::PhoneClient::new(
            discovered.base.as_str(),
            SessionToken::new(minted.jwt.expose().to_owned()),
        )
        .map_err(|_unusable| SignInFault::UnusableAddress)?;
        if let Some(fingerprint) = &self.settings.app.device_fingerprint {
            phone = phone.with_device_fingerprint(fingerprint.clone());
        }
        let session = Session::start(SessionParts {
            facts: discovered.facts.clone(),
            instance: discovered.instance.clone(),
            jwt: minted.jwt,
            phone,
            platform: self.platform.clone(),
            stream_policy: self.settings.stream_policy,
            sign_in: self.cell.clone(),
            paths: self.paths(),
        })
        .await;
        if let Some(established) = &self.established {
            established(&session);
        }
        self.cell.update(|state| {
            if state.step == (SignInStep::Exchanging { path }) {
                state.step = SignInStep::SignedIn;
                state.phase = Phase::Content;
                state.signed_out = None;
            }
        });
        Ok(session)
    }
}

fn normalized(address: &str) -> Result<Url, SignInFault> {
    let trimmed = address.trim().trim_end_matches('/');
    let url = Url::parse(trimmed).map_err(|_unparsable| SignInFault::UnusableAddress)?;
    if url.cannot_be_a_base() || url.host().is_none() {
        return Err(SignInFault::UnusableAddress);
    }
    Ok(url)
}

async fn discover(base: &Url) -> Result<Discovered, SignInFault> {
    let address = base.as_str().trim_end_matches('/').to_owned();
    let document: BridgeDiscovery = SystempromptClient::new(&address)
        .map_err(|_unusable| SignInFault::UnusableAddress)?
        .get_bridge_discovery()
        .await
        .map_err(|error| match error {
            systemprompt_client::ClientError::HttpError(source) => {
                systemprompt_client::certificate_refusal(&source)
                    .map_or(SignInFault::Unreachable, SignInFault::Certificate)
            },
            systemprompt_client::ClientError::ApiError { status: 404, .. }
            | systemprompt_client::ClientError::JsonError(_) => SignInFault::NotAnInstance,
            _ => SignInFault::Unreachable,
        })?;
    if document.contract != DISCOVERY_CONTRACT {
        return Err(SignInFault::Incompatible);
    }
    let device_link = base
        .join(&document.device_link_path)
        .map_err(|_foreign| SignInFault::NotAnInstance)?;
    if device_link.origin() != base.origin() {
        return Err(SignInFault::NotAnInstance);
    }
    let http = HttpClient::new(USER_AGENT).map_err(|_no_client| SignInFault::Unreachable)?;
    let instance =
        SpClient::new(&address, http).map_err(|_refused| SignInFault::UnusableAddress)?;
    let floors = document.clients.version_floors();
    Ok(Discovered {
        facts: InstanceFacts {
            address,
            display_name: document.branding.display_name,
            sign_in_hint: document.branding.sign_in_hint,
            attachments: document.clients.attachments.clone(),
            floors,
        },
        clients: document.clients,
        base: base.clone(),
        device_link,
        instance,
    })
}

fn update_offer(
    document_clients: &DiscoveryClients,
    platform: DevicePlatform,
    address: &str,
) -> Option<UpdateOffer> {
    match platform {
        DevicePlatform::Android => document_clients.android.as_ref().map(|client| UpdateOffer {
            app_id: client.app_id.as_str().to_owned(),
            location: format!("{address}{}", client.download_path),
        }),
        DevicePlatform::Ios => document_clients.ios.as_ref().map(|client| UpdateOffer {
            app_id: client.app_id.as_str().to_owned(),
            location: client.link.clone(),
        }),
        DevicePlatform::Macos
        | DevicePlatform::Windows
        | DevicePlatform::Linux
        | DevicePlatform::Unknown => None,
    }
}

fn exchange_fault(error: &ClientError) -> SignInFault {
    match error {
        ClientError::Unauthorized { error_key, .. } => {
            if error_key.as_deref() == Some(EXCHANGE_CODE_EXPIRED) {
                SignInFault::CodeExpired
            } else {
                SignInFault::CodeRejected
            }
        },
        other => fault_of(other),
    }
}

const fn fault_of(error: &ClientError) -> SignInFault {
    match error {
        ClientError::Unauthorized { .. } | ClientError::SessionMismatch { .. } => {
            SignInFault::Refused
        },
        ClientError::RateLimited { retry_after, .. } => SignInFault::RateLimited {
            retry_after: *retry_after,
        },
        ClientError::Unreachable { .. } => SignInFault::Unreachable,
        ClientError::Incompatible {
            what: Incompatibility::NotAnInstance,
            ..
        } => SignInFault::NotAnInstance,
        ClientError::Incompatible { .. } => SignInFault::Incompatible,
        ClientError::Origin(_) | ClientError::InvalidInput { .. } => SignInFault::UnusableAddress,
        ClientError::SignatureInvalid { .. }
        | ClientError::KeyChanged { .. }
        | ClientError::Protocol { .. }
        | ClientError::Credential(_) => SignInFault::Refused,
    }
}
