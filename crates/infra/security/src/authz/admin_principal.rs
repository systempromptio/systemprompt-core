//! The request authenticator's stamp that a verified credential is an
//! administrator's.
//!
//! [`crate::JwtRequestAuthenticator`] builds an [`AdminPrincipal`] after it
//! has verified the token and the user row, only when the user type it
//! reconciled from both is Admin, and attaches it to the request context as
//! a credential stamp. A handler reads it with [`AdminPrincipal::of`], which
//! answers only for a context that is still Admin and still names the stamped
//! user. A context built by hand carries none, whatever its user type. The
//! stamp speaks for the request it was verified on: a copy of the context
//! kept past that request is not re-checked against a later demotion or
//! revocation, so `of` is read on the current request's context only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;
use systemprompt_models::auth::UserType;
use systemprompt_models::execution::context::RequestContext;

/// A verified administrator, stamped by the request authenticator.
///
/// Only this crate constructs one, so a handler or install middleware cannot
/// attach a principal it was not handed, and [`AdminPrincipal::of`] refuses a
/// copy carried onto another user's context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminPrincipal {
    user: UserId,
}

impl AdminPrincipal {
    pub(crate) const fn new(user: UserId) -> Self {
        Self { user }
    }

    #[must_use]
    pub fn of(req_ctx: &RequestContext) -> Option<&Self> {
        req_ctx.credential_stamp::<Self>().filter(|principal| {
            req_ctx.user_type() == UserType::Admin && principal.user == *req_ctx.user_id()
        })
    }

    #[must_use]
    pub const fn user(&self) -> &UserId {
        &self.user
    }
}
