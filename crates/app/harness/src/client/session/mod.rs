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
use systemprompt_client::{PhoneClient, PhoneError, StreamPolicy};
use systemprompt_device::client::{ClientError, ManifestFetch, ManifestKey, SpClient};
use systemprompt_device::protocol::Jwt;
use systemprompt_device::view::KeyFingerprint;
use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::sessions::ClientSurface;
use systemprompt_traits::OwnedTask;

use crate::client::core::{ClientContext, Fault, Phase, StateCell, admit, compiled_features};
use crate::client::sign_in::{
    InstanceFacts, PinError, SignInPath, SignInPlatform, SignInState, SignInStep,
};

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
    Prompt {
        offered: KeyFingerprint,
    },
    Trusted {
        pinned: KeyFingerprint,
    },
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
    BuildRefused { missing: Vec<PhoneFeature> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncFault {
    Unreachable,
    SignatureInvalid,
    Incompatible,
    Refused,
    Modes(Fault),
    PinUnreadable,
    PinUnwritable,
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
    watcher: Mutex<Option<OwnedTask<()>>>,
    busy: tokio::sync::Mutex<()>,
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
        let kept = match parts.platform.pins.pinned(&parts.facts.address) {
            Ok(kept) => kept,
            Err(error) => return self.pin_failed(error),
        };
        if let Some(pinned) = kept {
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

    async fn accept(&self, changed: bool) {
        let parts = &self.inner.parts;
        let ((false, KeyTrust::Prompt { offered }) | (true, KeyTrust::Changed { offered, .. })) =
            (changed, self.state().trust)
        else {
            return;
        };
        let served = match parts.instance.pubkey().await {
            Ok(served) => served,
            Err(error) => return self.sync_failed(&error),
        };
        if served.fingerprint() != &offered {
            *self.inner.offered.lock() = Some(served.clone());
            let pinned = match parts.platform.pins.pinned(&parts.facts.address) {
                Ok(kept) => kept.map(|key| key.fingerprint().clone()),
                Err(error) => return self.pin_failed(error),
            };
            self.inner.cell.update(|state| {
                state.trust = pinned.map_or_else(
                    || KeyTrust::Prompt {
                        offered: served.fingerprint().clone(),
                    },
                    |pinned| KeyTrust::Changed {
                        pinned,
                        offered: served.fingerprint().clone(),
                    },
                );
            });
            return;
        }
        if let Err(error) = parts.platform.pins.pin(&parts.facts.address, &served) {
            return self.pin_failed(error);
        }
        *self.inner.etag.lock() = None;
        self.inner.cell.update(|state| {
            state.trust = KeyTrust::Trusted { pinned: offered };
        });
        self.sync().await;
    }

    async fn sync(&self) {
        let parts = &self.inner.parts;
        let key = match parts.platform.pins.pinned(&parts.facts.address) {
            Ok(Some(key)) => key,
            Ok(None) => return,
            Err(error) => return self.pin_failed(error),
        };
        self.inner
            .cell
            .update(|state| state.sync = SyncState::Syncing);
        let etag = self.inner.etag.lock().clone();
        let fetched = parts
            .instance
            .manifest(&parts.jwt, &key, etag.as_deref(), true)
            .await;
        let now = parts.platform.clock.now();
        match fetched {
            Ok(ManifestFetch::NotModified) => self.inner.cell.update(|state| {
                state.phase = Phase::Content;
                state.sync = SyncState::Synced { at: now, etag };
            }),
            Ok(ManifestFetch::Fetched { manifest, etag, .. }) => {
                let policy = parts.platform.policy.member_policy(&manifest);
                let modes = match parts.phone.session_modes(ClientSurface::Phone).await {
                    Ok(modes) => modes,
                    Err(error) => return self.modes_failed(&error).await,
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

    async fn modes_failed(&self, error: &PhoneError) {
        let fault = Fault::from(error);
        if fault == Fault::CredentialRefused {
            return self.sign_out(SignOutReason::CredentialRefused).await;
        }
        let last_synced = self.last_synced();
        self.inner.cell.update(|state| {
            state.sync = SyncState::Failed {
                fault: SyncFault::Modes(fault),
                last_synced,
            };
        });
    }

    fn last_synced(&self) -> Option<DateTime<Utc>> {
        match self.state().sync {
            SyncState::Synced { at, .. } => Some(at),
            SyncState::Failed { last_synced, .. } => last_synced,
            SyncState::NotStarted | SyncState::Syncing | SyncState::Stopped(_) => None,
        }
    }

    fn pin_failed(&self, error: PinError) {
        let fault = match error {
            PinError::Unreadable => SyncFault::PinUnreadable,
            PinError::Write => SyncFault::PinUnwritable,
        };
        let last_synced = self.last_synced();
        self.inner.cell.update(|state| {
            state.phase = Phase::Content;
            state.sync = SyncState::Failed { fault, last_synced };
        });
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
        let task = OwnedTask::spawn("client-refusal-watch", async move {
            loop {
                if *refusals.borrow_and_update() {
                    if let Some(inner) = weak.upgrade() {
                        let session = Self { inner };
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
        drop(self.inner.watcher.lock().replace(task));
    }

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
        let ended = self.inner.context.lock().take();
        if let Some(context) = ended {
            context.revoke();
        }
        drop(self.inner.watcher.lock().take());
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
