//! The knowledge slice: what a knowledge client is built from
//! ([`InstanceAccess`]).
//!
//! The knowledge routes belong to an extension, and so does their client; it
//! is built from an instance address and a session token. [`App::knowledge`]
//! hands a Rust host those two for the signed-in session. The token never
//! crosses the generated binding, and its `Debug` is redacted. A host builds
//! its client again after each sign-in: the access of an ended session is
//! refused by the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::SessionToken;

use crate::app::App;
use crate::error::MobileError;
use crate::features;

/// The signed-in instance's address and the session's bearer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceAccess {
    pub base_url: String,
    pub token: SessionToken,
}

impl App {
    pub fn knowledge(&self) -> Result<InstanceAccess, MobileError> {
        let context = self.signed_in()?.context()?;
        let phone = features::live(&context)?.phone();
        Ok(InstanceAccess {
            base_url: phone.base_url().to_owned(),
            token: phone.token().clone(),
        })
    }
}
