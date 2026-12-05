//! Proof that a read of every user's rows is made on admin authority.
//!
//! [`AdminAuthority`] is the required first argument of every estate-wide
//! admin read. It is built three ways: from a verified administrator's
//! [`AdminPrincipal`] ([`AdminAuthority::from_admin`]), which only this
//! crate's request authenticator mints; by an operator CLI command, which runs
//! as the installation's operator with the profile's database credentials
//! ([`AdminAuthority::__from_operator`]); and by a scheduled job, which acts
//! as the system and not as any user ([`AdminAuthority::__from_system`]).
//!
//! `scripts/lint-hidden-constructors.py` confines the two hidden
//! constructors to their owners. The gate scans core only: an install or
//! extension crate outside core can call them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;

use super::AdminPrincipal;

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
    #[must_use]
    pub fn from_admin(principal: &AdminPrincipal) -> Self {
        Self {
            kind: AdminAuthorityKind::Administrator(principal.user().clone()),
        }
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
