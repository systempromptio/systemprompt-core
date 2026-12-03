//! Who may hold a relay device, asked of the users domain.
//!
//! The relay's tables never read `users`: that table is the users domain's.
//! Every step that creates or refreshes a device asks [`RelayAccounts`]
//! whether the person is an active, interactive account, and a phone's token
//! is issued for the [`MobileAccount`] it answers with. Production reads it
//! through [`UsersDirectory`], over `systemprompt-users`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;

use async_trait::async_trait;
use systemprompt_identifiers::UserId;
use systemprompt_users::{User, UserError, UserRepository};

use crate::auth::RelayAuthError;

/// An active person a relay device may belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobileAccount {
    pub user: UserId,
    pub name: String,
    pub email: String,
    pub roles: Vec<String>,
}

/// The users directory could not answer.
#[derive(Debug, thiserror::Error)]
#[error("the users directory could not be read")]
pub struct RelayAccountsError(#[source] pub Box<dyn std::error::Error + Send + Sync>);

/// Resolves a person for the relay. `#[async_trait]` because the relay
/// state holds it as an `Arc<dyn RelayAccounts>`.
#[async_trait]
pub trait RelayAccounts: Send + Sync + Debug {
    async fn find_person(&self, user: &UserId)
    -> Result<Option<MobileAccount>, RelayAccountsError>;
}

/// [`RelayAccounts`] over the users domain's repository.
#[derive(Debug, Clone)]
pub struct UsersDirectory {
    users: UserRepository,
}

impl UsersDirectory {
    #[must_use]
    pub const fn new(users: UserRepository) -> Self {
        Self { users }
    }
}

fn person(user: User) -> Option<MobileAccount> {
    let admitted = user.is_active()
        && user.account_kind.allows_interactive_login()
        && !user.is_bot
        && !user.is_scanner;
    admitted.then_some(MobileAccount {
        user: user.id,
        name: user.name,
        email: user.email,
        roles: user.roles,
    })
}

pub async fn require_person(
    accounts: &dyn RelayAccounts,
    user: &UserId,
) -> Result<MobileAccount, RelayAuthError> {
    accounts
        .find_person(user)
        .await?
        .ok_or(RelayAuthError::UnknownUser)
}

#[async_trait]
impl RelayAccounts for UsersDirectory {
    async fn find_person(
        &self,
        user: &UserId,
    ) -> Result<Option<MobileAccount>, RelayAccountsError> {
        let found = self
            .users
            .find_by_id(user)
            .await
            .map_err(|error: UserError| RelayAccountsError(Box::new(error)))?;
        Ok(found.and_then(person))
    }
}
