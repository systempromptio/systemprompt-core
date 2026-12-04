//! What a member's declared client call is made with: the signed-in
//! instance's address and the person's bearer ([`InstanceAccess`]).
//!
//! A member whose routes the core does not know declares its calls (id,
//! method, path relative to the instance, audience) in the composition's
//! client-calls slot, and its client is built from what
//! [`App::instance_access`] hands a Rust host. The bearer is the person's
//! session token, so only a person-audience call is made with it. The token
//! never crosses the generated binding, and its `Debug` is redacted. A host
//! builds its client again after each sign-in: the access of an ended session
//! is refused by the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::SessionToken;
use url::Url;

use crate::app::App;
use crate::error::MobileError;
use crate::features;

/// The signed-in instance's address and the session's bearer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceAccess {
    pub base_url: Url,
    pub token: SessionToken,
}

impl InstanceAccess {
    pub fn url(&self, path: &str) -> Result<Url, MobileError> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|()| MobileError::InvalidAddress)?
            .pop_if_empty()
            .extend(path.split('/').filter(|segment| !segment.is_empty()));
        Ok(url)
    }
}

impl App {
    pub fn instance_access(&self) -> Result<InstanceAccess, MobileError> {
        let context = self.signed_in()?.context()?;
        let phone = features::live(&context)?.phone();
        let base_url =
            Url::parse(phone.base_url()).map_err(|_unparsable| MobileError::InvalidAddress)?;
        Ok(InstanceAccess {
            base_url,
            token: phone.token().clone(),
        })
    }
}
