//! The read-only face of the sealed user directory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;

use super::{AuthResult, AuthUser, DynUserProvider};

#[derive(Clone)]
pub struct UserLookup(DynUserProvider);

impl UserLookup {
    #[must_use]
    pub const fn new(users: DynUserProvider) -> Self {
        Self(users)
    }

    pub async fn find_by_id(&self, id: &UserId) -> AuthResult<Option<AuthUser>> {
        self.0.find_by_id(id).await
    }

    pub async fn find_by_email(&self, email: &str) -> AuthResult<Option<AuthUser>> {
        self.0.find_by_email(email).await
    }
}

impl std::fmt::Debug for UserLookup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserLookup").finish_non_exhaustive()
    }
}
