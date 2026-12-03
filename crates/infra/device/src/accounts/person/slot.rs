//! Where an account's person session lives: the sealed refresh token (in the
//! account store when the sign-in was kept, in memory otherwise), the
//! UI-session token held in memory, and the steps that install and drop them.
//!
//! A refreshed session is installed only while the refresh token it used is
//! still the one held, so a refresh that finishes after a sign-out or a drop
//! brings nothing back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::client::{CredentialError, PersonUiClient, SpClient, UiSession};
use crate::protocol::Jwt;
use crate::protocol::ids::AccountId;
use crate::secure::SealedString;

use crate::accounts::handle::Accounts;
use crate::accounts::person::pkce::{PersonGrant, PersonPkce};
use crate::accounts::person::renewal::PersonRenewal;
use crate::accounts::store::PersonRecord;

#[derive(Debug, Default)]
pub(crate) struct PersonState {
    pub(crate) taken: bool,
    pub(crate) client: Option<PersonUiClient>,
    pub(crate) slots: HashMap<AccountId, PersonSlot>,
    pub(crate) locks: HashMap<AccountId, Arc<tokio::sync::Mutex<()>>>,
    pub(crate) code_page: Option<PendingCodePage>,
}

/// The proof key of a code page opened for the person's session, kept until
/// the code it shows is pasted back.
#[derive(Debug)]
pub(crate) struct PendingCodePage {
    pub(crate) base: String,
    pub(crate) pkce: PersonPkce,
}

#[derive(Debug)]
pub(crate) struct PersonSlot {
    pub(crate) refresh: Option<SealedString>,
    pub(crate) kept: bool,
    pub(crate) held: Option<HeldUi>,
    pub(crate) renewal: Option<PersonRenewal>,
}

#[derive(Debug, Clone)]
pub(crate) struct HeldUi {
    pub(crate) access: Jwt,
    pub(crate) minted_at: DateTime<Utc>,
    pub(crate) expires_at: DateTime<Utc>,
}

/// Where a UI session being installed came from: a sign-in, kept or not, or
/// the renewal of a held refresh token.
pub(crate) enum Origin<'a> {
    SignIn { keep: bool },
    Renewal(&'a Source),
}

/// The refresh token a renewal starts from and where it is kept.
pub(crate) struct Source {
    pub(crate) refresh: SealedString,
    pub(crate) kept: bool,
}

impl Accounts {
    pub(crate) fn person_held(&self, account: &AccountId) -> bool {
        let state = self.inner.state.lock();
        let in_memory = state
            .person
            .slots
            .get(account)
            .is_some_and(|slot| slot.refresh.is_some() || slot.held.is_some());
        let held = state.current_credential(account).is_some()
            && (in_memory || stored_source(&state, account).is_some());
        drop(state);
        held
    }

    pub(crate) fn person_source(&self, account: &AccountId) -> Option<Source> {
        let state = self.inner.state.lock();
        let in_memory = state.person.slots.get(account).and_then(|slot| {
            slot.refresh.clone().map(|refresh| Source {
                refresh,
                kept: slot.kept,
            })
        });
        let source = in_memory.or_else(|| {
            stored_source(&state, account).map(|refresh| Source {
                refresh,
                kept: true,
            })
        });
        drop(state);
        source
    }

    pub(crate) fn person_lock(&self, account: &AccountId) -> Arc<tokio::sync::Mutex<()>> {
        let mut state = self.inner.state.lock();
        Arc::clone(state.person.locks.entry(account.clone()).or_default())
    }

    pub(crate) async fn begin_person_session(
        &self,
        client: &SpClient,
        account: &AccountId,
        grant: Option<PersonGrant>,
        keep: bool,
    ) {
        self.drop_person(account);
        let (Some(grant), Some(person)) = (grant, self.person_client()) else {
            return;
        };
        match client
            .redeem_ui_code(&person, &grant.code, &grant.verifier)
            .await
        {
            Ok(session) => {
                match self.install_person(account, &person, session, Origin::SignIn { keep }) {
                    Ok(_) => tracing::info!(account = %account, "person session opened"),
                    Err(error) => {
                        tracing::info!(account = %account, error = %error, "person session not kept");
                    },
                }
            },
            Err(error) => {
                tracing::info!(
                    account = %account,
                    error = %error,
                    "the UI code was not redeemed; no person session"
                );
            },
        }
    }

    pub(crate) fn install_person(
        &self,
        account: &AccountId,
        person: &PersonUiClient,
        session: UiSession,
        origin: Origin<'_>,
    ) -> Result<HeldUi, CredentialError> {
        let (used, kept) = match origin {
            Origin::SignIn { keep } => (None, keep),
            Origin::Renewal(source) => (Some(&source.refresh), source.kept),
        };
        let refresh = match &session.refresh {
            Some(token) => Some(
                SealedString::seal(&*self.inner.sealer, token.expose())
                    .map_err(|_unsealed| CredentialError::Insecure)?,
            ),
            None => used.cloned(),
        };
        let held = HeldUi {
            access: session.access,
            minted_at: Utc::now(),
            expires_at: session.expires_at,
        };
        {
            let mut state = self.inner.state.lock();
            let held_refresh = state
                .person
                .slots
                .get(account)
                .and_then(|slot| slot.refresh.clone())
                .or_else(|| stored_source(&state, account));
            let current = state.current_credential(account).is_some()
                && used.is_none_or(|used| held_refresh.as_ref() == Some(used));
            if !current {
                return Err(CredentialError::SignedOut);
            }
            let renewal = self.person_renewal(&mut state.person, account);
            state.person.slots.insert(
                account.clone(),
                PersonSlot {
                    refresh: refresh.clone(),
                    kept,
                    held: Some(held.clone()),
                    renewal,
                },
            );
        }
        if kept && let Some(refresh) = refresh {
            self.store_person(account, person, refresh);
        }
        self.publish();
        Ok(held)
    }

    pub(crate) fn drop_person(&self, account: &AccountId) {
        let memory = self.forget_person_memory(account);
        let stored = self
            .inner
            .state
            .lock()
            .store
            .find(account)
            .is_some_and(|r| r.person.is_some());
        if stored
            && let Err(error) = self.mutate_store(|store, _| {
                store.find_mut(account)?.person = None;
                Ok(())
            })
        {
            tracing::warn!(account = %account, error = %error, "the person session could not be forgotten");
        }
        if memory || stored {
            tracing::info!(account = %account, "person session dropped");
            self.publish();
        }
    }

    pub(crate) fn forget_person_memory(&self, account: &AccountId) -> bool {
        let removed = {
            let mut state = self.inner.state.lock();
            state.person.locks.remove(account);
            state.person.slots.remove(account)
        };
        removed.is_some_and(|slot| {
            if let Some(renewal) = slot.renewal {
                renewal.stop();
            }
            true
        })
    }

    pub(crate) fn clear_person_access(&self, account: &AccountId) {
        if let Some(slot) = self.inner.state.lock().person.slots.get_mut(account) {
            slot.held = None;
        }
    }

    fn store_person(&self, account: &AccountId, person: &PersonUiClient, refresh: SealedString) {
        let written = self.mutate_store(|store, _| {
            store.find_mut(account)?.person =
                Some(PersonRecord::new(person.client_id.clone(), refresh));
            Ok(())
        });
        if let Err(error) = written {
            tracing::warn!(account = %account, error = %error, "the person session could not be stored");
        }
    }
}

fn stored_source(
    state: &crate::accounts::state::State,
    account: &AccountId,
) -> Option<SealedString> {
    let client = state.person.client.as_ref()?;
    let record = state.store.find(account)?.person.as_ref()?;
    (record.client_id == client.client_id).then(|| record.refresh.clone())
}
