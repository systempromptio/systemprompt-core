//! The manifest sync and its outcomes: a fetched or unchanged manifest, the
//! modes the instance offers, the faults a sync reads as, the refusals every
//! feature machine reports, and sign-out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Weak};

use chrono::{DateTime, Utc};
use systemprompt_client::PhoneError;
use systemprompt_device::accounts::PersonHold;
use systemprompt_device::client::{ClientError, ManifestFetch};
use systemprompt_models::sessions::ClientSurface;
use systemprompt_traits::OwnedTask;

use super::state::{
    Features, KeyTrust, PersonEnded, SignOutReason, SignedOut, SyncFault, SyncState, SyncStop,
};
use super::{Inner, Session};
use crate::client::core::{ClientContext, Fault, Phase, admit};
use crate::client::sign_in::{PinError, SignInStep, host_refusal};

impl Session {
    pub(super) async fn sync(&self) {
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
                let admission = admit(&parts.features, &parts.product_features, &policy, &modes);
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
                self.key_changed(KeyTrust::Changed { pinned, offered });
            },
            Err(error) if error.is_unauthorized() => {
                self.sign_out(SignOutReason::CredentialRefused).await;
            },
            Err(error) => match host_refusal(&error) {
                Some(fault) => self.host_refused(fault),
                None => self.sync_failed(&error),
            },
        }
    }

    fn key_changed(&self, trust: KeyTrust) {
        let parts = &self.inner.parts;
        let stop = if parts.platform.pins.is_managed(&parts.facts.address) {
            SyncStop::ManagedKeyMismatch
        } else {
            SyncStop::KeyChanged
        };
        self.inner.cell.update(|state| {
            state.phase = Phase::Content;
            state.trust = trust;
            state.sync = SyncState::Stopped(stop);
        });
    }

    pub(super) async fn modes_failed(&self, error: &PhoneError) {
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

    pub(super) fn last_synced(&self) -> Option<DateTime<Utc>> {
        match self.state().sync {
            SyncState::Synced { at, .. } => Some(at),
            SyncState::Failed { last_synced, .. } => last_synced,
            SyncState::NotStarted | SyncState::Syncing | SyncState::Stopped(_) => None,
        }
    }

    pub(super) fn pin_failed(&self, error: PinError) {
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

    pub(super) fn sync_failed(&self, error: &ClientError) {
        let fault = match error {
            ClientError::SignatureInvalid { .. } => SyncFault::SignatureInvalid,
            ClientError::Incompatible { .. } => SyncFault::Incompatible,
            ClientError::Unauthorized { .. } | ClientError::RouteRefused { .. } => {
                SyncFault::Refused
            },
            _ => SyncFault::Unreachable,
        };
        let last_synced = self.last_synced();
        self.inner.cell.update(|state| {
            state.phase = Phase::Content;
            state.sync = SyncState::Failed { fault, last_synced };
        });
    }

    pub(super) fn watch_refusals(&self, context: &ClientContext) {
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

    pub(super) async fn sign_out(&self, reason: SignOutReason) {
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
        let person = person_ended(parts.person.as_ref()).await;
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
                person,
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

async fn person_ended(person: Option<&PersonHold>) -> PersonEnded {
    let Some(hold) = person.filter(|hold| hold.is_held()) else {
        return PersonEnded::NotHeld;
    };
    if hold.sign_out().await.acknowledged {
        PersonEnded::Acknowledged
    } else {
        PersonEnded::LocalOnly
    }
}
