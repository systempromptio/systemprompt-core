//! The [`Permission`] scope set and its hierarchy.
//!
//! [`Permission`] is the PBAC grant carried in a token's `scope`.
//! [`Permission::grants`] decides whether a held permission satisfies a
//! required one: `admin` satisfies every scope, every scope satisfies
//! `anonymous`, and `user`, `admin:member` and each service or hook scope
//! are satisfied only by themselves (or `admin`). A remote session of an
//! administrator carries the narrow `admin:member` grant in place of full
//! administrative reach. That grant satisfies a requirement of `admin:member`
//! (the tools a server declares in that class) and never a requirement of
//! `admin`.
//! [`Permission::hierarchy_level`] is a display/sort order only and never an
//! access decision. [`Permission::admits`] is the one rule deciding whether
//! held permissions may use a service that declares required scopes: the proxy
//! applies it to a request's token and the schedule service to a schedule's
//! owner at create, edit and every fire. [`parse_permissions`]
//! / [`permissions_to_string`] are the space-delimited wire codec.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use super::enums::UserType;
use crate::errors::{ParseEnumError, ServicesValidationError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    Admin,
    User,
    Anonymous,
    A2a,
    Mcp,
    Service,
    #[serde(rename = "hook:govern")]
    HookGovern,
    #[serde(rename = "hook:track")]
    HookTrack,
    #[serde(rename = "admin:member")]
    AdminMember,
}

impl Permission {
    pub const ALL_VARIANTS: &'static [&'static str] = &[
        "admin",
        "user",
        "anonymous",
        "a2a",
        "mcp",
        "service",
        "hook:govern",
        "hook:track",
        "admin:member",
    ];

    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::User => "user",
            Self::Anonymous => "anonymous",
            Self::A2a => "a2a",
            Self::Mcp => "mcp",
            Self::Service => "service",
            Self::HookGovern => "hook:govern",
            Self::HookTrack => "hook:track",
            Self::AdminMember => "admin:member",
        }
    }

    pub fn is_valid_role(role: &str) -> bool {
        Self::ALL_VARIANTS.contains(&role)
    }

    pub fn validate_roles(roles: &[String]) -> Result<(), Vec<String>> {
        let invalid: Vec<String> = roles
            .iter()
            .filter(|r| !Self::is_valid_role(r))
            .cloned()
            .collect();

        if invalid.is_empty() {
            Ok(())
        } else {
            Err(invalid)
        }
    }

    pub const fn as_user_type(self) -> UserType {
        match self {
            Self::Admin => UserType::Admin,
            Self::User | Self::AdminMember => UserType::User,
            Self::A2a => UserType::A2a,
            Self::Mcp => UserType::Mcp,
            Self::Service | Self::HookGovern | Self::HookTrack => UserType::Service,
            Self::Anonymous => UserType::Anon,
        }
    }

    pub const fn from_user_type(user_type: UserType) -> Self {
        match user_type {
            UserType::Admin => Self::Admin,
            UserType::User => Self::User,
            UserType::A2a => Self::A2a,
            UserType::Mcp => Self::Mcp,
            UserType::Service => Self::Service,
            UserType::Anon | UserType::Unknown => Self::Anonymous,
        }
    }

    pub const fn is_user_role(&self) -> bool {
        matches!(
            self,
            Self::Admin | Self::User | Self::AdminMember | Self::Anonymous
        )
    }

    pub const fn is_service_scope(&self) -> bool {
        matches!(
            self,
            Self::A2a | Self::Mcp | Self::Service | Self::HookGovern | Self::HookTrack
        )
    }

    pub const fn is_hook_scope(&self) -> bool {
        matches!(self, Self::HookGovern | Self::HookTrack)
    }

    pub const fn hierarchy_level(&self) -> u8 {
        match self {
            Self::Admin => 100,
            Self::AdminMember => 60,
            Self::User => 50,
            Self::Service => 40,
            Self::A2a => 30,
            Self::Mcp => 20,
            Self::HookGovern | Self::HookTrack => 15,
            Self::Anonymous => 10,
        }
    }

    pub const fn grants(&self, required: &Self) -> bool {
        matches!(
            (self, required),
            (Self::Admin, _)
                | (_, Self::Anonymous)
                | (Self::User, Self::User)
                | (Self::AdminMember, Self::AdminMember)
                | (Self::Service, Self::Service)
                | (Self::A2a, Self::A2a)
                | (Self::Mcp, Self::Mcp)
                | (Self::HookGovern, Self::HookGovern)
                | (Self::HookTrack, Self::HookTrack)
        )
    }

    #[must_use]
    pub fn admits(required_scopes: &[String], oauth_required: bool, held: &[Self]) -> bool {
        if !oauth_required {
            return true;
        }
        required_scopes.iter().any(|scope| {
            Self::from_str(scope)
                .is_ok_and(|required| held.iter().any(|permission| permission.grants(&required)))
        })
    }

    pub fn user_permissions() -> Vec<Self> {
        vec![Self::Admin, Self::User, Self::Anonymous]
    }

    pub fn service_permissions() -> Vec<Self> {
        vec![Self::A2a, Self::Mcp, Self::Service]
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for Permission {
    type Err = ParseEnumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "admin" => Ok(Self::Admin),
            "user" => Ok(Self::User),
            "anonymous" => Ok(Self::Anonymous),
            "a2a" => Ok(Self::A2a),
            "mcp" => Ok(Self::Mcp),
            "service" => Ok(Self::Service),
            "hook:govern" => Ok(Self::HookGovern),
            "hook:track" => Ok(Self::HookTrack),
            "admin:member" => Ok(Self::AdminMember),
            _ => Err(ParseEnumError::new("permission", s)),
        }
    }
}

pub fn permissions_to_string(permissions: &[Permission]) -> String {
    permissions
        .iter()
        .map(Permission::as_str)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_permissions(s: &str) -> Result<Vec<Permission>, ParseEnumError> {
    s.split_whitespace().map(Permission::from_str).collect()
}

pub fn roles_to_string(roles: &[String]) -> String {
    roles.join(" ")
}

pub fn parse_roles(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_owned).collect()
}

pub fn validate_required_scopes(
    owner: &str,
    scopes: &[Permission],
    service_only: bool,
) -> Result<(), ServicesValidationError> {
    if service_only {
        return scopes
            .iter()
            .find(|s| s.is_user_role())
            .map_or(Ok(()), |scope| {
                Err(ServicesValidationError::ServiceOnlyNamesUserScope {
                    owner: owner.to_owned(),
                    scope: *scope,
                    scopes: scopes.to_vec(),
                })
            });
    }
    if scopes.is_empty() || scopes.iter().any(Permission::is_user_role) {
        return Ok(());
    }
    Err(ServicesValidationError::UnreachableByUsers {
        owner: owner.to_owned(),
        scopes: scopes.to_vec(),
    })
}
