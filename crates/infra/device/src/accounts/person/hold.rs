//! One person's UI session held beside a device credential outside the account
//! store, as a phone holds it.
//!
//! [`PersonHold::open`] redeems the device link's `ui_code` with the sign-in's
//! [`PersonPkce`] verifier and keeps the refresh token through the caller's
//! [`PersonKeep`] (the platform's sealed store); [`PersonHold::restore`]
//! finds a kept one again. The UI-session token is memory only. Renewals run
//! one at a time and present the device's PAT, the key the session is bound
//! to; a rotated refresh token is kept only while the hold still stands, and
//! one that cannot be kept ends the session. A refusal of the grant ends the
//! session and forgets the kept token.
//!
//! [`PersonHold::sign_out`] ends the session at once, so no renewal installs
//! anything after it, and waits out a renewal in flight; it asks the instance
//! to revoke the family, then forgets the kept token whatever the instance
//! answered, and reports whether the instance acknowledged the sign-out (an
//! acknowledgement is no proof of revocation: `/revoke` answers 200 for a token
//! it refuses too). Nothing here logs a token.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use parking_lot::Mutex;

use crate::client::{ClientError, PersonUiClient, SpClient, UiSession};
use crate::protocol::{Jwt, Pat, RefreshToken, UiCode};

use super::pkce::PersonPkce;

/// Where a phone keeps the person's refresh token: the platform's sealed
/// store, one entry per instance beside the device credential.
pub trait PersonKeep: Send + Sync + fmt::Debug {
    fn keep(&self, refresh: &RefreshToken) -> Result<(), PersonKeepError>;
    fn open(&self) -> Result<Option<RefreshToken>, PersonKeepError>;
    fn forget(&self) -> Result<(), PersonKeepError>;
}

/// Why the person's refresh token could not be kept, read or forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PersonKeepError {
    #[error("the secure store is unavailable")]
    Unavailable,
    #[error("the kept refresh token does not read back")]
    Unreadable,
    #[error("the refresh token could not be written or removed")]
    Write,
}

/// Why no person session was opened from a device link's `ui_code`.
#[derive(Debug, thiserror::Error)]
#[expect(
    variant_size_differences,
    reason = "the client error is already one boxed pointer beside a one-byte cause"
)]
pub enum PersonOpenError {
    #[error("the instance did not redeem the UI code")]
    Redeem(#[source] Box<ClientError>),
    #[error("the instance answered without a refresh token")]
    NoRefresh,
    #[error("the refresh token could not be kept")]
    Keep(#[source] PersonKeepError),
}

/// What signing the person out did: whether the instance acknowledged the
/// sign-out, and whether the kept refresh token was forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonSignOut {
    pub acknowledged: bool,
    pub forgotten: bool,
}

/// What a [`PersonHold`] is built from.
pub struct PersonHoldParts {
    pub client: PersonUiClient,
    pub instance: SpClient,
    pub device: Pat,
    pub keep: Arc<dyn PersonKeep>,
}

/// One person's UI session. Cheap to clone; see the module documentation.
#[derive(Clone)]
pub struct PersonHold {
    pub(super) inner: Arc<HoldInner>,
}

pub(super) struct HoldInner {
    pub(super) parts: PersonHoldParts,
    pub(super) state: Mutex<HoldState>,
    pub(super) renewing: tokio::sync::Mutex<()>,
}

#[derive(Default)]
pub(super) struct HoldState {
    pub(super) held: Option<HeldAccess>,
    pub(super) ended: bool,
}

#[derive(Clone)]
pub(super) struct HeldAccess {
    pub(super) access: Jwt,
    pub(super) minted_at: DateTime<Utc>,
    pub(super) expires_at: DateTime<Utc>,
}

impl HeldAccess {
    pub(super) fn of(session: &UiSession) -> Self {
        Self {
            access: session.access.clone(),
            minted_at: Utc::now(),
            expires_at: session.expires_at,
        }
    }
}

impl PersonHold {
    pub async fn open(
        parts: PersonHoldParts,
        pkce: PersonPkce,
        code: UiCode,
    ) -> Result<Self, PersonOpenError> {
        let grant = pkce.grant(code);
        let session = parts
            .instance
            .redeem_ui_code(&parts.client, &grant.code, &grant.verifier)
            .await
            .map_err(|error| PersonOpenError::Redeem(Box::new(error)))?;
        drop(grant);
        let refresh = session.refresh.as_ref().ok_or(PersonOpenError::NoRefresh)?;
        parts.keep.keep(refresh).map_err(PersonOpenError::Keep)?;
        tracing::info!("person session opened");
        Ok(Self::holding(
            parts,
            HoldState {
                held: Some(HeldAccess::of(&session)),
                ended: false,
            },
        ))
    }

    #[must_use]
    pub fn restore(parts: PersonHoldParts) -> Option<Self> {
        match parts.keep.open() {
            Ok(Some(_kept)) => Some(Self::holding(parts, HoldState::default())),
            Ok(None) => None,
            Err(PersonKeepError::Unreadable) => {
                tracing::warn!("the kept person session does not read back; forgetting it");
                if let Err(error) = parts.keep.forget() {
                    tracing::warn!(%error, "the unreadable person session could not be forgotten");
                }
                None
            },
            Err(error) => {
                tracing::info!(%error, "the kept person session cannot be read now");
                None
            },
        }
    }

    fn holding(parts: PersonHoldParts, state: HoldState) -> Self {
        Self {
            inner: Arc::new(HoldInner {
                parts,
                state: Mutex::new(state),
                renewing: tokio::sync::Mutex::new(()),
            }),
        }
    }

    #[must_use]
    pub fn is_held(&self) -> bool {
        !self.inner.state.lock().ended
    }

    pub async fn sign_out(&self) -> PersonSignOut {
        let held = {
            let mut state = self.inner.state.lock();
            state.ended = true;
            state.held.take()
        };
        let _renewing = self.inner.renewing.lock().await;
        let acknowledged = match self.inner.parts.keep.open() {
            Ok(Some(refresh)) => self.revoke(held, refresh).await,
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(%error, "the kept person session did not read back for revocation");
                false
            },
        };
        let forgotten = self.inner.parts.keep.forget();
        if let Err(error) = &forgotten {
            tracing::warn!(%error, "the person session could not be forgotten");
        }
        tracing::info!(acknowledged, "person signed out");
        PersonSignOut {
            acknowledged,
            forgotten: forgotten.is_ok(),
        }
    }

    async fn revoke(&self, held: Option<HeldAccess>, refresh: RefreshToken) -> bool {
        let parts = &self.inner.parts;
        let live = held.filter(|held| held.expires_at > Utc::now() + TimeDelta::seconds(10));
        let (bearer, refresh) = match live {
            Some(held) => (held.access, refresh),
            None => match parts
                .instance
                .refresh_ui_session(&parts.client, &refresh, &parts.device)
                .await
            {
                Ok(session) => {
                    let rotated = session.refresh.unwrap_or(refresh);
                    (session.access, rotated)
                },
                Err(error) => {
                    tracing::info!(%error, "no UI-session token to revoke the family with");
                    return false;
                },
            },
        };
        match parts.instance.revoke_ui_session(&bearer, &refresh).await {
            Ok(()) => true,
            Err(error) => {
                tracing::info!(%error, "the instance did not confirm the person's revocation");
                false
            },
        }
    }
}

impl fmt::Debug for PersonHoldParts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonHoldParts")
            .field("client", &self.client.client_id)
            .field("instance", &self.instance.base())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for PersonHold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonHold")
            .field("held", &self.is_held())
            .finish_non_exhaustive()
    }
}
