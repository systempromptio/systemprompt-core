//! The role names `admin users role assign` accepts: the built-in roles
//! (`admin`, `user`, `anonymous`) and every role an admitted member declares
//! with `Contributions::role`, read from the kernel's [`CatalogRoleNames`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::authz::CatalogRoleNames;
use systemprompt_users::UserRole;

const BUILT_IN: [UserRole; 3] = [UserRole::Admin, UserRole::User, UserRole::Anonymous];

/// A role name that is neither built in nor declared by an admitted member.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "Unknown role '{role}'. Valid roles: {valid}. (\"Platform admin\" is not a role — it is the \
     admin role plus membership in the platform organization, managed by the deployment, not by \
     this command.)"
)]
pub struct UnknownRoleError {
    pub role: String,
    pub valid: String,
}

#[must_use]
pub fn assignable_role_names(catalog: &CatalogRoleNames) -> Vec<String> {
    let mut names: Vec<String> = BUILT_IN.iter().map(|r| r.as_str().to_owned()).collect();
    for name in catalog.names() {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

pub fn check_assignable_roles(
    roles: &[String],
    catalog: &CatalogRoleNames,
) -> Result<(), UnknownRoleError> {
    let names = assignable_role_names(catalog);
    roles
        .iter()
        .find(|role| !names.contains(role))
        .map_or(Ok(()), |role| {
            Err(UnknownRoleError {
                role: role.clone(),
                valid: names.join(", "),
            })
        })
}
