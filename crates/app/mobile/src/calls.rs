//! What a member's declared client call is made with: the signed-in
//! instance's address and the person's bearer ([`InstanceAccess`]).
//!
//! A member whose routes the core does not know declares its calls (id,
//! method, path relative to the instance, audience) in the composition's
//! client-calls slot, and its client is built from what
//! [`App::instance_access`] hands a Rust host: the harness client's
//! [`InstanceAccess`] of the signed-in context, whose `url` refuses a path
//! that leaves the instance's origin. The bearer is the person's session
//! token, so only a person-audience call is made with it. The token never
//! crosses the generated binding, and its `Debug` is redacted. A host builds
//! its client again after each sign-in: the access of an ended session is
//! refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_harness::client::core::InstanceAccess;
use systemprompt_harness::client::core::InstanceAccessError;

use crate::app::App;
use crate::error::MobileError;
use crate::features;

impl App {
    pub fn instance_access(&self) -> Result<InstanceAccess, MobileError> {
        let context = self.signed_in()?.context()?;
        match features::live(&context)?.instance_access() {
            Ok(access) => Ok(access),
            Err(InstanceAccessError::Revoked) => Err(MobileError::NotSignedIn),
            Err(InstanceAccessError::Path(_unresolved)) => Err(MobileError::InvalidAddress),
        }
    }
}
