//! The person at this computer, beside the agent credential the engine uses.
//!
//! A desktop app signs in once, and the engine, its tools and the projected
//! MCP servers act with the account's bridge credential, which the instance
//! treats as an agent. When the host names its `person_ui` client, the
//! device-link sign-in also opens the person's UI session, which the instance
//! treats as the person: it can accept or reject an agent's proposal, share,
//! trash and move.
//!
//! [`PersonSession`] is that session as the host's own surfaces reach it: a
//! [`DriveClient`] and a generic [`PersonClient`] built on the person's
//! token for the active account. It is taken once from the [`Accounts`]
//! (`Accounts::take_person_sessions`), so the composition root takes it before
//! it builds the extension context; it is never inserted into
//! `SpContext::handles`, never handed to an engine half, a tool or the MCP
//! projection, and a later attempt to take it from the same accounts gets
//! `None`. Whether a Drive act is offered at all stays the instance's
//! enablement (`DriveHandle::is_withheld`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_device::accounts::{Accounts, AccountsError, AccountsSnapshot, PersonSessions};
use systemprompt_device::client::{CredentialSource, HttpClient, PersonUiClient, SpClient};
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_drive::client::DriveClient;
use tokio::sync::watch;

/// Why no person client could be built.
#[derive(Debug, thiserror::Error)]
pub enum PersonAbsent {
    #[error("no account is active")]
    NoActiveAccount,
    #[error("the active account holds no person session")]
    NotHeld,
    #[error("the active account's instance client could not be built")]
    Instance(#[source] AccountsError),
}

/// The person's UI session as only the host holds it. Cheap to clone.
#[derive(Clone)]
pub struct PersonSession {
    sessions: PersonSessions,
    accounts: Accounts,
    http: HttpClient,
}

/// A client of the active account's instance authenticated as the person:
/// its credentials hand out the UI-session token, renewed before it expires
/// and once more after the instance refuses it.
#[derive(Clone)]
pub struct PersonClient {
    account: AccountId,
    instance: SpClient,
    credentials: Arc<dyn CredentialSource>,
    http: HttpClient,
}

impl PersonSession {
    #[must_use]
    pub fn take(accounts: &Accounts, http: HttpClient, client: PersonUiClient) -> Option<Self> {
        let sessions = accounts.take_person_sessions(client)?;
        Some(Self {
            sessions,
            accounts: accounts.clone(),
            http,
        })
    }

    #[must_use]
    pub fn is_held(&self) -> bool {
        self.accounts
            .active_id()
            .is_some_and(|account| self.sessions.is_held(&account))
    }

    #[must_use]
    pub fn is_held_for(&self, account: &AccountId) -> bool {
        self.sessions.is_held(account)
    }

    #[must_use]
    pub fn changes(&self) -> watch::Receiver<AccountsSnapshot> {
        self.accounts.subscribe()
    }

    pub fn client(&self) -> Result<PersonClient, PersonAbsent> {
        let account = self
            .accounts
            .active_id()
            .ok_or(PersonAbsent::NoActiveAccount)?;
        let credentials = self
            .sessions
            .credentials(&account)
            .ok_or(PersonAbsent::NotHeld)?;
        let instance = self
            .accounts
            .client(&account)
            .map_err(PersonAbsent::Instance)?;
        Ok(PersonClient {
            account,
            instance,
            credentials,
            http: self.http.clone(),
        })
    }

    pub fn drive(&self) -> Result<DriveClient, PersonAbsent> {
        self.client().map(|client| client.drive())
    }

    pub fn sign_out(&self) {
        if let Some(account) = self.accounts.active_id() {
            self.sessions.drop_session(&account);
        }
    }
}

impl PersonClient {
    #[must_use]
    pub const fn account(&self) -> &AccountId {
        &self.account
    }

    #[must_use]
    pub const fn instance(&self) -> &SpClient {
        &self.instance
    }

    #[must_use]
    pub const fn credentials(&self) -> &Arc<dyn CredentialSource> {
        &self.credentials
    }

    #[must_use]
    pub const fn http(&self) -> &HttpClient {
        &self.http
    }

    #[must_use]
    pub fn drive(&self) -> DriveClient {
        DriveClient::new(
            &self.instance,
            self.http.clone(),
            Arc::clone(&self.credentials),
        )
    }
}

impl fmt::Debug for PersonSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonSession")
            .field("held", &self.is_held())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for PersonClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonClient")
            .field("account", &self.account)
            .field("instance", &self.instance.base())
            .finish_non_exhaustive()
    }
}
