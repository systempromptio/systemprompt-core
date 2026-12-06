//! The person's UI session beside each account's agent credential.
//!
//! A sign-in through the device link asks for the person's UI session too when
//! the host named its `person_ui` client: the page carries a PKCE challenge,
//! the redemption a `ui_code`, and the verifier turns it into a UI-session
//! token and a refresh token. An instance that offers no `ui_code` leaves the
//! person session absent; that is never a sign-in failure. A PAT sign-in has
//! no device link, so it never holds one.
//!
//! The refresh token is sealed and kept in the account store beside the device
//! credential (memory only for a sign-in not kept); the UI-session token is
//! memory only, renewed before it expires and after the instance refuses it.
//! A refresh the instance refuses, signing out and removing the account all
//! drop the person session.
//!
//! [`Accounts::take_person_sessions`] hands the [`PersonSessions`] out once:
//! the host's composition root takes it before it builds anything an agent can
//! reach, so a later caller holding the same accounts (an engine half, a tool)
//! gets `None`.
//!
//! [`PersonHold`] is one person's UI session held outside the account store,
//! as a phone holds it beside its device credential: the same PKCE pair, the
//! same grants and the same one-renewal-at-a-time rule, with the refresh token
//! kept through the caller's [`PersonKeep`] and the token sent only by the
//! hold's own calls to the person routes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod challenge;
mod hold;
mod hold_calls;
mod hold_renew;
mod pkce;
mod refresh;
mod renewal;
mod slot;

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;

use crate::client::{CredentialError, CredentialSource, Freshness, PersonUiClient};
use crate::protocol::Jwt;
use systemprompt_identifiers::AccountId;

use crate::accounts::handle::Accounts;

pub use challenge::PersonStepUp;
pub use hold::{
    PersonHold, PersonHoldParts, PersonKeep, PersonKeepError, PersonOpenError, PersonSignOut,
};
pub use hold_calls::{PersonAnswer, PersonBody, PersonCallError, PersonRequest};
pub(crate) use pkce::PersonGrant;
pub use pkce::PersonPkce;
pub(crate) use slot::{PendingCodePage, PersonState};

/// The person's UI sessions of these accounts, as only the host holds them.
///
/// Cheap to clone. `is_held` says whether an account holds a person session;
/// `credentials` hands out the UI-session tokens of one, renewed on demand,
/// for a client such as a `DriveClient`. A token the instance refuses after a
/// renewal drops the person session, never the account.
#[derive(Clone)]
pub struct PersonSessions {
    accounts: Accounts,
}

impl Accounts {
    #[must_use]
    pub fn take_person_sessions(&self, client: PersonUiClient) -> Option<PersonSessions> {
        {
            let mut state = self.inner.state.lock();
            if state.person.taken {
                drop(state);
                tracing::warn!("the person sessions were already handed out; refusing again");
                return None;
            }
            state.person.taken = true;
            state.person.client = Some(client);
        }
        Some(PersonSessions {
            accounts: self.clone(),
        })
    }

    pub(crate) fn person_client(&self) -> Option<PersonUiClient> {
        self.inner.state.lock().person.client.clone()
    }
}

impl PersonSessions {
    #[must_use]
    pub fn is_held(&self, account: &AccountId) -> bool {
        self.accounts.person_held(account)
    }

    #[must_use]
    pub fn credentials(&self, account: &AccountId) -> Option<Arc<dyn CredentialSource>> {
        self.is_held(account).then(|| {
            let source: Arc<dyn CredentialSource> = Arc::new(PersonCredentials {
                accounts: self.accounts.clone(),
                account: account.clone(),
            });
            source
        })
    }

    pub fn drop_session(&self, account: &AccountId) {
        self.accounts.drop_person(account);
    }
}

impl fmt::Debug for PersonSessions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonSessions").finish_non_exhaustive()
    }
}

struct PersonCredentials {
    accounts: Accounts,
    account: AccountId,
}

#[async_trait]
impl CredentialSource for PersonCredentials {
    async fn jwt(&self, freshness: Freshness) -> Result<Jwt, CredentialError> {
        self.accounts.person_jwt(&self.account, freshness).await
    }

    async fn rejected(&self) {
        tracing::warn!(
            account = %self.account,
            "the instance refused a fresh UI-session token; dropping the person session"
        );
        self.accounts.drop_person(&self.account);
    }
}
