//! Typed values a credential verifier attaches to the context it builds.
//!
//! A stamp is a value the verifier inserts after it has checked the
//! credential, such as the security crate's admin principal. Any code can
//! attach a value of a type it can construct, so what a stamp proves rests on
//! who can construct its type. A stamp is never serialised: a context
//! rebuilt from the wire carries none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::RequestContext;

impl RequestContext {
    #[must_use]
    pub fn with_credential_stamp<T: Clone + Send + Sync + 'static>(mut self, stamp: T) -> Self {
        self.stamps.insert(stamp);
        self
    }

    #[must_use]
    pub fn credential_stamp<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.stamps.get::<T>()
    }
}
