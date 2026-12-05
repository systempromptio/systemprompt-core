//! The signed-in session: who is signed in, the trust of the instance's
//! manifest key, the manifest sync and the features it admits, the context
//! every feature machine is built from, and sign-out.
//!
//! The first manifest key is offered for trust before anything is applied;
//! once accepted it is pinned. A manifest signed by another key stops the
//! sync and applies nothing until the user accepts the changed key. A
//! credential the instance refuses, seen by this machine or any feature
//! machine, signs the session out with that reason. Sign-out removes the
//! sealed credential and revokes the device's push token on the instance; a
//! person's UI session held beside it is revoked on the instance and its
//! kept token wiped whatever the instance answers, and the outcome says
//! whether the instance acknowledged the sign-out.
//!
//! The person's UI session is handed out once ([`Session::take_person`]) to
//! the composition; it is never part of the [`ClientContext`] the feature
//! machines are built from.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use systemprompt_client::{PhoneClient, StreamPolicy};
use systemprompt_device::accounts::PersonHold;
use systemprompt_device::client::{ManifestKey, SpClient};
use systemprompt_device::protocol::Jwt;
use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_traits::OwnedTask;

use crate::client::core::{ClientContext, Phase, ProductFeature, StateCell};
use crate::client::sign_in::{InstanceFacts, SignInPath, SignInPlatform, SignInState};

mod state;
pub use state::{
    Features, KeyTrust, PersonEnded, SessionAction, SessionState, SessionUser, SignOutReason,
    SignedOut, SyncFault, SyncState, SyncStop,
};
mod refused;
mod sync;

pub(crate) struct SessionParts {
    pub(crate) facts: InstanceFacts,
    pub(crate) instance: SpClient,
    pub(crate) jwt: Jwt,
    pub(crate) phone: PhoneClient,
    pub(crate) platform: SignInPlatform,
    pub(crate) stream_policy: StreamPolicy,
    pub(crate) features: Vec<PhoneFeatureId>,
    pub(crate) product_features: Vec<ProductFeature>,
    pub(crate) sign_in: StateCell<SignInState>,
    pub(crate) paths: Vec<SignInPath>,
    pub(crate) person: Option<PersonHold>,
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
    person_handed: AtomicBool,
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
                person_handed: AtomicBool::new(false),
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

    #[must_use]
    pub fn take_person(&self) -> Option<PersonHold> {
        let person = self.inner.parts.person.as_ref()?;
        if self.inner.person_handed.swap(true, Ordering::SeqCst) {
            tracing::warn!("the person session was already handed out; refusing again");
            return None;
        }
        Some(person.clone())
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
        if changed && parts.platform.pins.is_managed(&parts.facts.address) {
            return;
        }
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
}
