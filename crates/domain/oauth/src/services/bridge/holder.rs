//! The identity a bridge token is signed for.
//!
//! A token whose purpose is a remote role's is signed for its owner with
//! administrative reach removed: the `user` permission, plus `admin:member`
//! when the owner holds `admin` (the narrow grant a server's declared
//! member-admin tools admit, never a stand-in for `admin`), the owner's
//! roles without `admin` (and with `user`), and the owner's attributes
//! unchanged, since the entitlements a role's tools rest on are read from
//! them. Every other bridge token carries its owner as loaded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::auth::{AuthenticatedUser, BaseRoles, Permission};
use systemprompt_models::sessions::is_role_purpose;

#[must_use]
pub fn bridge_holder(owner: &AuthenticatedUser, purpose: Option<&str>) -> AuthenticatedUser {
    let mut holder = owner.clone();
    if purpose.is_some_and(is_role_purpose) {
        holder.permissions = if owner.is_admin() {
            vec![Permission::AdminMember, Permission::User]
        } else {
            vec![Permission::User]
        };
        holder.roles.retain(|role| role != BaseRoles::ADMIN);
        if !holder.roles.iter().any(|role| role == BaseRoles::USER) {
            holder.roles.push(BaseRoles::USER.to_owned());
        }
    }
    holder
}
