//! The UI-session token a [`PersonHold`]'s calls carry.
//!
//! The held one when it is fresh enough, otherwise one renewed under the
//! hold's lock, so concurrent callers share one rotation and a rotated refresh
//! token is never presented twice. A renewed pair is installed only while the
//! hold still stands, and a sign-out ends the hold and then waits for the
//! renewal lock, so a renewal that finishes after a sign-out brings nothing
//! back. The token is handed to no caller: only the hold's own calls send it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;

use crate::accounts::schedule::satisfies;
use crate::client::{CredentialError, Freshness, UiSession};
use crate::protocol::Jwt;

use super::hold::{HeldAccess, PersonHold};
use super::refresh::minted_since;

impl PersonHold {
    fn held(&self) -> Option<HeldAccess> {
        let state = self.inner.state.lock();
        if state.ended {
            return None;
        }
        state.held.clone()
    }

    pub(super) async fn access(&self, freshness: Freshness) -> Result<Jwt, CredentialError> {
        let observed = match self.held() {
            Some(held) if satisfies(held.expires_at, Utc::now(), freshness) => {
                return Ok(held.access);
            },
            held => held.map(|held| held.minted_at),
        };
        let _renewing = self.inner.renewing.lock().await;
        if let Some(held) = self.held()
            && Some(held.minted_at) != observed
            && satisfies(held.expires_at, Utc::now(), minted_since(freshness))
        {
            return Ok(held.access);
        }
        self.renew().await
    }

    async fn renew(&self) -> Result<Jwt, CredentialError> {
        if !self.is_held() {
            return Err(CredentialError::SignedOut);
        }
        let parts = &self.inner.parts;
        let refresh = match parts.keep.open() {
            Ok(Some(refresh)) => refresh,
            Ok(None) => {
                self.end();
                return Err(CredentialError::SignedOut);
            },
            Err(_unreadable) => return Err(CredentialError::Insecure),
        };
        match parts
            .instance
            .refresh_ui_session(&parts.client, &refresh, &parts.device)
            .await
        {
            Ok(session) => self.install(&session),
            Err(error) if error.ends_ui_session() => {
                tracing::info!(error = %error, "the person session ended");
                self.end();
                Err(CredentialError::Refused)
            },
            Err(error) => Err(CredentialError::Mint(Box::new(error))),
        }
    }

    fn install(&self, session: &UiSession) -> Result<Jwt, CredentialError> {
        let mut state = self.inner.state.lock();
        if state.ended {
            return Err(CredentialError::SignedOut);
        }
        if let Some(refresh) = &session.refresh
            && let Err(error) = self.inner.parts.keep.keep(refresh)
        {
            state.ended = true;
            state.held = None;
            drop(state);
            tracing::warn!(%error, "the rotated refresh token could not be kept; the person session ends");
            self.forget();
            return Err(CredentialError::Insecure);
        }
        state.held = Some(HeldAccess::of(session));
        drop(state);
        Ok(session.access.clone())
    }

    pub fn end_locally(&self) -> bool {
        let held = self.is_held();
        self.end();
        held
    }

    pub(super) fn end(&self) {
        {
            let mut state = self.inner.state.lock();
            state.ended = true;
            state.held = None;
        }
        self.forget();
    }

    fn forget(&self) {
        if let Err(error) = self.inner.parts.keep.forget() {
            tracing::warn!(%error, "the person session could not be forgotten");
        }
    }
}
