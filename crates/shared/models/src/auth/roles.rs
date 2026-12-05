//! Built-in role name constants, and the permissions a user's stored roles
//! carry in an interactive token ([`BaseRoles::permissions_for`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::permission::Permission;

#[derive(Debug, Copy, Clone)]
pub struct BaseRoles;

impl BaseRoles {
    pub const ANONYMOUS: &'static str = "anonymous";
    pub const USER: &'static str = "user";
    pub const ADMIN: &'static str = "admin";

    #[must_use]
    pub fn permission_for(roles: &[String]) -> Permission {
        if roles.iter().any(|role| role == Self::ADMIN) {
            Permission::Admin
        } else {
            Permission::User
        }
    }

    #[must_use]
    pub fn permissions_for(roles: &[String]) -> Vec<Permission> {
        match Self::permission_for(roles) {
            Permission::Admin => vec![Permission::Admin, Permission::User],
            held => vec![held],
        }
    }
}
