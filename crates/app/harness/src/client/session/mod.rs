//! The signed-in session: who is signed in, the trust of the instance's
//! manifest key, the manifest sync and the features it admits, the context
//! every feature machine is built from, and sign-out.
//!
//! The first manifest key is offered for trust before anything is applied;
//! once accepted it is pinned. A manifest signed by another key stops the
//! sync and applies nothing until the user accepts the changed key. A
//! credential the instance refuses, seen by this machine or any feature
//! machine, signs the session out with that reason. Sign-out removes the
//! sealed credential and revokes the device's push token on the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Weak};

use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use systemprompt_client::{PhoneClient, StreamPolicy};
use systemprompt_device::client::{ClientError, ManifestFetch, ManifestKey, SpClient};
use systemprompt_device::protocol::Jwt;
use systemprompt_device::view::KeyFingerprint;
use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::sessions::ClientSurface;
use tokio::task::AbortHandle;

use crate::client::core::{ClientContext, Fault, Phase, StateCell, admit, compiled_features};
use crate::client::sign_in::{InstanceFacts, SignInPath, SignInPlatform, SignInState, SignInStep};

/// Why a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignOutReason {
    UserSignedOut,
    CredentialRefused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionUser {
    pub user_id: Option<UserId>,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

/// The trust of the instance's manifest key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyTrust {
    Checking,
    /// First use: the offered key waits for the user's acceptance.
    Prompt { offered: KeyFingerprint },
    Trusted { pinned: KeyFingerprint },
    /// The instance now signs with another key; nothing is applied.
    Changed {
        pinned: KeyFingerprint,
        offered: KeyFingerprint,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStop {
    AwaitingKeyTrust,
    KeyChanged,
    SignedOut,
    /// The instance requires features this build does not include.
    BuildRefused { missing: Vec<PhoneFeature> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncFault {
    Unreachable,
    SignatureInvalid,
    Incompatible,
    Refused,
    Modes(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncState {
    NotStarted,
    Syncing,
    Synced {
        at: DateTime<Utc>,
        etag: Option<String>,
    },
    Stopped(SyncStop),
    Failed {
        fault: SyncFault,
        last_synced: Option<DateTime<Utc>>,
    },
}

/// What the applied policy admits on this surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Features {
    pub admitted: Vec<PhoneFeature>,
    pub disabled: Vec<PhoneFeature>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedOut {
    pub reason: SignOutReason,
    pub credential_removed: bool,
    pub push_token_revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub phase: Phase,
    pub instance: InstanceFacts,
    pub user: Option<SessionUser>,
    pub trust: KeyTrust,
    pub sync: SyncState,
    pub features: Option<Features>,
    pub signed_out: Option<SignedOut>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    AcceptKey,
    AcceptChangedKey,
    Sync,
    SignOut,
    Foreground,
    Background,
}

pub(crate) struct SessionParts {
    pub(crate) facts: InstanceFacts,
    pub(crate) instance: SpClient,
    pub(crate) jwt: Jwt,
    pub(crate) phone: PhoneClient,
    pub(crate) platform: SignInPlatform,
    pub(crate) stream_policy: StreamPolicy,
    pub(crate) sign_in: StateCell<SignInState>,
    pub(crate) paths: Vec<SignInPath>,
}

/// The signed-in session. Cheap to clone.
#[derive(Clone)]
pub struct Session {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("state", &self.inner.cell.get())
            .finish_non_exhaustive()
    }
}

struct Inner {
    cell: StateCell<SessionState>,
    parts: SessionParts,
    context: Mutex<Option<ClientContext>>,
    etag: Mutex<Option<String>>,
    offered: Mutex<Option<ManifestKey>>,
    watcher: Mutex<Option<AbortHandle>>,
    busy: tokio::sync::Mutex<()>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(watcher) = self.watcher.get_mut().take() {
            watcher.abort();
        }
    }
}

impl Session {
    pub(crate) async fn start(parts: SessionParts) -> Self {
        let session = Self {
            inner: Arc::new(Inner {
                cell: StateCell::new(SessionState {
                    phase: Phase::Loading,
                    instance: parts.facts.clone(),
                    user: None,
                    trust: KeyTrust::Checking,
                    sync: SyncState::NotStarted,
                    features: None,
                    signed_out: None,
                }),
                parts,
                context: Mutex::new(None),
                etag: Mutex::new(None),
                offered: Mutex::new(None),
                watcher: Mutex::new(None),
                busy: tokio::sync::Mutex::new(()),
            }),
        };
        {
            let _busy = session.inner.busy.lock().await;
            session.open().await;
        }
        session
    }

    #[must_use]
    pub fn state(&self) -> SessionState {
        self.inner.cell.get()
    }

    #[must_use]
    pub fn cell(&self) -> &StateCell<SessionState> {
        &self.inner.cell
    }

    /// The context feature machines are built from, once a manifest has
    /// been applied and while the session is signed in.
    #[must_use]
    pub fn context(&self) -> Option<ClientContext> {
        self.inner.context.lock().clone()
    }

    pub async fn act(&self, action: SessionAction) {
        let parts = &self.inner.parts;
        match action {
            SessionAction::Foreground => return parts.platform.lifecycle.foreground(),
            SessionAction::Background => return parts.platform.lifecycle.background(),
            SessionAction::AcceptKey
            | SessionAction::AcceptChangedKey
            | SessionAction::Sync
            | SessionAction::SignOut => {},
        }
        let _busy = self.inner.busy.lock().await;
        if self.state().signed_out.is_some() {
            return;
        }
        match action {
            SessionAction::AcceptKey => self.accept(false).await,
            SessionAction::AcceptChangedKey => self.accept(true).await,
            SessionAction::Sync => {
                if matches!(self.state().trust, KeyTrust::Trusted { .. }) {
                    self.sync().await;
                }
            },
            SessionAction::SignOut => self.sign_out(SignOutReason::UserSignedOut).await,
            SessionAction::Foreground | SessionAction::Background => {},
        }
    }

    async fn open(&self) {
        let parts = &self.inner.parts;
        match parts.instance.whoami(&parts.jwt).await {
            Ok(whoami) => self.inner.cell.update(|state| {
                state.user = Some(SessionUser {
                    user_id: whoami.user_id,
                    display_name: whoami.display_name,
                    email: whoami.email,
                });
            }),
            Err(error) if error.is_unauthorized() => {
                return self.sign_out(SignOutReason::CredentialRefused).await;
            },
            Err(_unknown_user) => {},
        }
        if let Some(pinned) = parts.platform.pins.pinned(&parts.facts.address) {
            self.inner.cell.update(|state| {
                state.trust = KeyTrust::Trusted {
                    pinned: pinned.fingerprint().clone(),
                };
            });
            return self.sync().await;
        }
        match parts.instance.pubkey().await {
            Ok(offered) => {
                let fingerprint = offered.fingerprint().clone();
                *self.inner.offered.lock() = Some(offered);
                self.inner.cell.update(|state| {
                    state.phase = Phase::Content;
                    state.trust = KeyTrust::Prompt {
                        offered: fingerprint,
                    };
                    state.sync = SyncState::Stopped(SyncStop::AwaitingKeyTrust);
                });
            },
            Err(error) => self.sync_failed(&error),
        }
    }

    /// Pins the offered key when the instance still serves it, then syncs.
    async fn accept(&self, changed: bool) {
        let parts = &self.inner.parts;
        let offered = match (changed, self.state().trust) {
            (false, KeyTrust::Prompt { offered }) | (true, KeyTrust::Changed { offered, .. }) => {
                offered
            },
            _ => return,
        };
        let served = match parts.instance.pubkey().await {
            Ok(served) => served,
            Err(error) => return self.sync_failed(&error),
        };
        if served.fingerprint() != &offered {
            *self.inner.offered.lock() = Some(served.clone());
            let pinned = parts
                .platform
                .pins
                .pinned(&parts.facts.address)
                .map(|key| key.fingerprint().clone());
            self.inner.cell.update(|state| {
                state.trust = match pinned {
                    Some(pinned) => KeyTrust::Changed {
                        pinned,
                        offered: served.fingerprint().clone(),
                    },
                    None => KeyTrust::Prompt {
                        offered: served.fingerprint().clone(),
                    },
                };
            });
            return;
        }
        parts.platform.pins.pin(&parts.facts.address, &served);
        *self.inner.etag.lock() = None;
        self.inner.cell.update(|state| {
            state.trust = KeyTrust::Trusted { pinned: offered };
        });
        self.sync().await;
    }

    async fn sync(&self) {
        let parts = &self.inner.parts;
        let Some(key) = parts.platform.pins.pinned(&parts.facts.address) else {
            return;
        };
        self.inner.cell.update(|state| state.sync = SyncState::Syncing);
        let etag = self.inner.etag.lock().clone();
        let fetched = parts
            .instance
            .manifest(&parts.jwt, &key, etag.as_deref(), false)
            .await;
        let now = parts.platform.clock.now();
        match fetched {
            Ok(ManifestFetch::NotModified) => self.inner.cell.update(|state| {
                state.phase = Phase::Content;
                state.sync = SyncState::Synced { at: now, etag };
            }),
            Ok(ManifestFetch::Fetched {
                manifest, etag, ..
            }) => {
                let policy = parts.platform.policy.member_policy(&manifest);
                let modes = match parts.phone.session_modes(ClientSurface::Phone).await {
                    Ok(modes) => modes,
                    Err(error) => {
                        let fault = Fault::from(&error);
                        if fault == Fault::CredentialRefused {
                            return self.sign_out(SignOutReason::CredentialRefused).await;
                        }
                        let last_synced = self.last_synced();
                        return self.inner.cell.update(|state| {
                            state.sync = SyncState::Failed {
                                fault: SyncFault::Modes(fault),
                                last_synced,
                            };
                        });
                    },
                };
                let admission = admit(&compiled_features(), &policy, &modes);
                let missing = admission.missing_required();
                if !missing.is_empty() {
                    return self.inner.cell.update(|state| {
                        state.phase = Phase::Content;
                        state.sync = SyncState::Stopped(SyncStop::BuildRefused { missing });
                    });
                }
                let features = Features {
                    admitted: admission.features(),
                    disabled: admission.disabled(),
                };
                let context = ClientContext::new(
                    parts.phone.clone(),
                    admission,
                    Arc::clone(&parts.platform.clock),
                    parts.platform.lifecycle.clone(),
                    parts.stream_policy,
                    parts.facts.attachments.clone(),
                );
                self.watch_refusals(&context);
                *self.inner.context.lock() = Some(context);
                (*self.inner.etag.lock()).clone_from(&etag);
                self.inner.cell.update(|state| {
                    state.phase = Phase::Content;
                    state.features = Some(features);
                    state.sync = SyncState::Synced { at: now, etag };
                });
            },
            Err(ClientError::KeyChanged { pinned, offered }) => {
                self.inner.cell.update(|state| {
                    state.phase = Phase::Content;
                    state.trust = KeyTrust::Changed { pinned, offered };
                    state.sync = SyncState::Stopped(SyncStop::KeyChanged);
                });
            },
            Err(error) if error.is_unauthorized() => {
                self.sign_out(SignOutReason::CredentialRefused).await;
            },
            Err(error) => self.sync_failed(&error),
        }
    }

    fn last_synced(&self) -> Option<DateTime<Utc>> {
        match self.state().sync {
            SyncState::Synced { at, .. } => Some(at),
            SyncState::Failed { last_synced, .. } => last_synced,
            SyncState::NotStarted | SyncState::Syncing | SyncState::Stopped(_) => None,
        }
    }

    fn sync_failed(&self, error: &ClientError) {
        let fault = match error {
            ClientError::SignatureInvalid { .. } => SyncFault::SignatureInvalid,
            ClientError::Incompatible { .. } => SyncFault::Incompatible,
            ClientError::Unauthorized { .. } => SyncFault::Refused,
            _ => SyncFault::Unreachable,
        };
        let last_synced = self.last_synced();
        self.inner.cell.update(|state| {
            state.phase = Phase::Content;
            state.sync = SyncState::Failed { fault, last_synced };
        });
    }

    fn watch_refusals(&self, context: &ClientContext) {
        let weak: Weak<Inner> = Arc::downgrade(&self.inner);
        let mut refusals = context.refusals();
        let task = tokio::spawn(async move {
            loop {
                if *refusals.borrow_and_update() {
                    if let Some(inner) = weak.upgrade() {
                        let session = Session { inner };
                        let _busy = session.inner.busy.lock().await;
                        session.sign_out(SignOutReason::CredentialRefused).await;
                    }
                    return;
                }
                if refusals.changed().await.is_err() {
                    return;
                }
            }
        });
        if let Some(previous) = self.inner.watcher.lock().replace(task.abort_handle()) {
            previous.abort();
        }
    }

    /// Ends the session: the push token is revoked on the instance when the
    /// user signed out (a refused credential cannot revoke anything), the
    /// sealed credential is removed, and sign-in returns to its options with
    /// the reason.
    async fn sign_out(&self, reason: SignOutReason) {
        if self.state().signed_out.is_some() {
            return;
        }
        let parts = &self.inner.parts;
        let push_token_revoked = match reason {
            SignOutReason::UserSignedOut => parts
                .phone
                .revoke_push_token()
                .await
                .is_ok_and(|revocation| revocation.revoked),
            SignOutReason::CredentialRefused => false,
        };
        let credential_removed = parts.platform.vault.forget(&parts.facts.address).is_ok();
        self.inner.context.lock().take();
        if let Some(watcher) = self.inner.watcher.lock().take() {
            watcher.abort();
        }
        self.inner.cell.update(|state| {
            state.phase = Phase::Content;
            state.sync = SyncState::Stopped(SyncStop::SignedOut);
            state.signed_out = Some(SignedOut {
                reason,
                credential_removed,
                push_token_revoked,
            });
        });
        let paths = parts.paths.clone();
        parts.sign_in.update(|state| {
            state.step = SignInStep::Options { paths };
            state.phase = Phase::Content;
            state.signed_out = Some(reason);
        });
    }
}
