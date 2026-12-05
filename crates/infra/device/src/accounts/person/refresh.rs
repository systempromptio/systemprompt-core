//! Handing out an account's UI-session token: the held one when it is fresh
//! enough, otherwise one renewed from the refresh token under the account's
//! person lock, so concurrent callers share one rotation and a rotated refresh
//! token is never presented twice. Each renewal presents the account's PAT,
//! the device key the session is bound to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};

use crate::accounts::error::AccountsError;
use crate::client::{CredentialError, Freshness};
use crate::protocol::{Jwt, Pat, RefreshToken};
use systemprompt_identifiers::AccountId;

use crate::accounts::handle::Accounts;
use crate::accounts::person::slot::{HeldUi, Origin};
use crate::accounts::schedule::satisfies;

impl Accounts {
    pub(crate) async fn person_jwt(
        &self,
        account: &AccountId,
        freshness: Freshness,
    ) -> Result<Jwt, CredentialError> {
        let observed = match self.held_ui(account) {
            Some(held) if satisfies(held.expires_at, Utc::now(), freshness) => {
                return Ok(held.access);
            },
            held => held.map(|held| held.minted_at),
        };
        let lock = self.person_lock(account);
        let _renewing = lock.lock().await;
        if let Some(held) = self.held_ui(account)
            && Some(held.minted_at) != observed
            && satisfies(held.expires_at, Utc::now(), minted_since(freshness))
        {
            return Ok(held.access);
        }
        self.renew_person(account).await.map(|held| held.access)
    }

    pub(crate) fn held_ui(&self, account: &AccountId) -> Option<HeldUi> {
        self.inner
            .state
            .lock()
            .person
            .slots
            .get(account)
            .and_then(|slot| slot.held.clone())
    }

    pub(crate) async fn renew_person(
        &self,
        account: &AccountId,
    ) -> Result<HeldUi, CredentialError> {
        let person = self.person_client().ok_or(CredentialError::SignedOut)?;
        let source = self
            .person_source(account)
            .ok_or(CredentialError::SignedOut)?;
        let opened = source
            .refresh
            .open(&*self.inner.sealer)
            .map_err(|_unopened| CredentialError::Insecure)?;
        let refresh =
            RefreshToken::new(opened.as_str()).map_err(|_empty| CredentialError::SignedOut)?;
        drop(opened);
        let device = self.device_pat(account)?;
        let client = self.client(account).map_err(|error| match error {
            AccountsError::Client(error) => CredentialError::Mint(Box::new(error)),
            _ => CredentialError::SignedOut,
        })?;
        match client.refresh_ui_session(&person, &refresh, &device).await {
            Ok(session) => self.install_person(
                account,
                &person,
                session,
                Origin {
                    used: Some(&source.refresh),
                    kept: source.kept,
                },
            ),
            Err(error) if error.ends_ui_session() => {
                tracing::info!(account = %account, error = %error, "the person session ended");
                self.drop_person(account);
                Err(CredentialError::Refused)
            },
            Err(error) => Err(CredentialError::Mint(Box::new(error))),
        }
    }

    fn device_pat(&self, account: &AccountId) -> Result<Pat, CredentialError> {
        let sealed = self
            .inner
            .state
            .lock()
            .current_credential(account)
            .ok_or(CredentialError::SignedOut)?;
        let opened = sealed
            .open(&*self.inner.sealer)
            .map_err(|_unopened| CredentialError::Insecure)?;
        Pat::new(opened.as_str()).map_err(|_empty| CredentialError::SignedOut)
    }

    pub(crate) fn person_expiry(
        &self,
        account: &AccountId,
    ) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        self.held_ui(account)
            .map(|held| (held.minted_at, held.expires_at))
    }
}

pub(super) const fn minted_since(freshness: Freshness) -> Freshness {
    match freshness {
        Freshness::Fresh => Freshness::Any,
        other => other,
    }
}
