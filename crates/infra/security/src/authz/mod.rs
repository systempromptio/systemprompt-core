//! Admin authority for the estate-wide reads.
//!
//! [`AdminPrincipal`] is the stamp the request authenticator attaches to a
//! context whose verified credential is an administrator's, and
//! [`AdminAuthority`] is the proof every estate-wide admin read takes first.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod admin_authority;
mod admin_principal;

pub use admin_authority::{AdminAuthority, AdminAuthorityKind};
pub use admin_principal::AdminPrincipal;
