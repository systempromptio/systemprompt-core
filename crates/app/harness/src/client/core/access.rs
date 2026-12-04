//! [`InstanceAccess`]: what a member's own client is built from on a signed-in
//! surface: the instance's address, the URL of a call the member declared, and
//! the session's bearer.
//!
//! A member that owns its routes also owns their client; core knows neither.
//! The surface hands that client the access of the signed-in session through
//! [`ClientContext::instance_access`], and the call's path (the `path` of the
//! member's `ClientCallDecl` on the desktop) resolves against the instance
//! with [`InstanceAccess::url`], which refuses a path that leaves the
//! instance's origin. The bearer's `Debug` is redacted, and the access of a
//! revoked context is refused: a host builds its client again after each
//! sign-in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use systemprompt_device::protocol::OriginError;
use systemprompt_device::protocol::origin::resolve_instance_path;
use systemprompt_identifiers::SessionToken;

use crate::client::core::context::ClientContext;

/// The signed-in instance's address and the session's bearer.
#[derive(Clone, PartialEq, Eq)]
pub struct InstanceAccess {
    base_url: String,
    token: SessionToken,
}

/// Why no access, or no call URL, could be handed out.
#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum InstanceAccessError {
    #[error("the signed-in session has ended")]
    Revoked,
    #[error("the call path does not resolve on the instance")]
    Path(#[from] OriginError),
}

impl InstanceAccess {
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    #[must_use]
    pub const fn token(&self) -> &SessionToken {
        &self.token
    }

    pub fn url(&self, path: &str) -> Result<url::Url, InstanceAccessError> {
        Ok(resolve_instance_path(&self.base_url, path)?)
    }
}

impl fmt::Debug for InstanceAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InstanceAccess")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl ClientContext {
    pub fn instance_access(&self) -> Result<InstanceAccess, InstanceAccessError> {
        if self.is_revoked() {
            return Err(InstanceAccessError::Revoked);
        }
        let phone = self.phone();
        Ok(InstanceAccess {
            base_url: phone.base_url().to_owned(),
            token: phone.token().clone(),
        })
    }
}
