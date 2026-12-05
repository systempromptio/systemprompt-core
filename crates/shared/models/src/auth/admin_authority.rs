//! Proof that a read of every user's rows is made on admin authority.
//!
//! [`AdminAuthority`] is the required first argument of every estate-wide
//! admin read. Within core it is built in three places only, each a hidden
//! constructor that `scripts/lint-hidden-constructors.py` confines to its
//! owners: an admin handler, from a request context whose user type is
//! Admin ([`AdminAuthority::__from_admin_route`]); an operator CLI command,
//! which runs as the installation's operator with the profile's database
//! credentials ([`AdminAuthority::__from_operator`]); and a scheduled job,
//! which acts as the system and not as any user
//! ([`AdminAuthority::__from_system`]).
//!
//! The admin-route proof is sound because the kernel's auth middleware is
//! the only production code that sets a context's user type to Admin, and
//! it does so from the verified token. The gate scans core only: an install
//! or extension crate outside core can call these constructors.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;

use crate::RequestContext;
use crate::auth::UserType;

/// Who holds the authority an [`AdminAuthority`] proves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminAuthorityKind {
    Administrator(UserId),
    Operator,
    System,
}

/// Proof of admin authority, required by every estate-wide admin read.
#[derive(Debug)]
pub struct AdminAuthority {
    kind: AdminAuthorityKind,
}

impl AdminAuthority {
    #[doc(hidden)]
    #[must_use]
    pub fn __from_admin_route(req_ctx: &RequestContext) -> Option<Self> {
        (req_ctx.user_type() == UserType::Admin).then(|| Self {
            kind: AdminAuthorityKind::Administrator(req_ctx.user_id().clone()),
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub const fn __from_operator() -> Self {
        Self {
            kind: AdminAuthorityKind::Operator,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub const fn __from_system() -> Self {
        Self {
            kind: AdminAuthorityKind::System,
        }
    }

    #[must_use]
    pub const fn kind(&self) -> &AdminAuthorityKind {
        &self.kind
    }
}
