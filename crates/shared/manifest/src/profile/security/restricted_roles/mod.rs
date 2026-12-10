//! Restricted roles (`security.restricted_roles`): the routes an account
//! holding one of them reaches, and nothing else.
//!
//! The profile declares [`RestrictedRoleConfig`] entries; boot compiles them
//! into [`RestrictedRoles`], which refuses a declaration that does not say
//! exactly what it confines. The kernel's restricted-role gate asks the
//! compiled value two questions about an account's current roles: whether they
//! confine it ([`RestrictedRoles::confines`]: it holds a restricted role and
//! not `admin`), and whether a request is on its list
//! ([`RestrictedRoles::admits`]). An account holding several restricted roles
//! reaches the routes of all of them.
//!
//! A route is a method set and a path template: literal segments, `{name}`
//! for one segment, and `{*name}` as the last segment for one or more. A
//! method is listed by name, so a `GET` entry does not admit `HEAD`. A
//! request path is matched only when it has one reading
//! ([`RestrictedRoles::is_unambiguous`]): an empty segment, a dot segment, an
//! encoded slash, backslash, semicolon, percent sign or control character, or
//! a malformed escape is refused rather than normalised. A `{name}` segment
//! matches only where the route the server chose takes a parameter there too,
//! so listing `/things/{id}` does not admit a literal `/things/export`
//! declared beside it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use systemprompt_models::auth::BaseRoles;

mod template;

pub use template::PathTemplateFault;
use template::{TemplateSegment, compile_template, matches_template, segments};

/// One restricted role and the routes an account holding it reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestrictedRoleConfig {
    pub role: String,

    #[serde(default)]
    pub routes: Vec<RestrictedRouteConfig>,
}

/// One entry of a restricted role's list: the methods and the path template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestrictedRouteConfig {
    pub methods: Vec<String>,
    pub path: String,
}

/// Why a `security.restricted_roles` declaration is refused at boot.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RestrictedRoleError {
    #[error("a restricted role has an empty name")]
    EmptyRole,
    #[error("restricted role {role:?} has whitespace around its name")]
    PaddedRole { role: String },
    #[error("the role {role:?} cannot be restricted: an administrator is never confined")]
    AdminRole { role: String },
    #[error("restricted role {role:?} is declared twice")]
    DuplicateRole { role: String },
    #[error("restricted role {role:?} lists {path:?} with no method")]
    NoMethods { role: String, path: String },
    #[error("restricted role {role:?} lists {path:?} with the unknown method {method:?}")]
    UnknownMethod {
        role: String,
        path: String,
        method: String,
    },
    #[error("restricted role {role:?} lists the malformed path template {path:?}: {fault}")]
    MalformedTemplate {
        role: String,
        path: String,
        #[source]
        fault: PathTemplateFault,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteVerb {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UnknownVerb;

impl FromStr for RouteVerb {
    type Err = UnknownVerb;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "GET" => Ok(Self::Get),
            "HEAD" => Ok(Self::Head),
            "POST" => Ok(Self::Post),
            "PUT" => Ok(Self::Put),
            "PATCH" => Ok(Self::Patch),
            "DELETE" => Ok(Self::Delete),
            "OPTIONS" => Ok(Self::Options),
            _ => Err(UnknownVerb),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RestrictedRoute {
    methods: Vec<RouteVerb>,
    template: Vec<TemplateSegment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RestrictedRole {
    name: String,
    routes: Vec<RestrictedRoute>,
}

/// The compiled restricted roles of a profile; empty confines no one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestrictedRoles(Vec<RestrictedRole>);

impl RestrictedRoles {
    pub fn compile(declared: &[RestrictedRoleConfig]) -> Result<Self, RestrictedRoleError> {
        let mut roles: Vec<RestrictedRole> = Vec::with_capacity(declared.len());
        for entry in declared {
            check_name(&entry.role)?;
            if roles
                .iter()
                .any(|held| held.name.eq_ignore_ascii_case(&entry.role))
            {
                return Err(RestrictedRoleError::DuplicateRole {
                    role: entry.role.clone(),
                });
            }
            let routes = entry
                .routes
                .iter()
                .map(|route| compile_route(&entry.role, route))
                .collect::<Result<Vec<_>, _>>()?;
            roles.push(RestrictedRole {
                name: entry.role.clone(),
                routes,
            });
        }
        Ok(Self(roles))
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn confines(&self, roles: &[String]) -> bool {
        !roles.iter().any(|role| role == BaseRoles::ADMIN) && self.held_by(roles).next().is_some()
    }

    #[must_use]
    pub fn admits(
        &self,
        roles: &[String],
        method: &str,
        path: &str,
        matched_route: Option<&str>,
    ) -> bool {
        let Ok(method) = method.parse::<RouteVerb>() else {
            return false;
        };
        let Some(presented) = segments(path) else {
            return false;
        };
        let matched: Option<Vec<&str>> =
            matched_route.map(|route| route.trim_start_matches('/').split('/').collect());
        self.held_by(roles)
            .flat_map(|role| &role.routes)
            .any(|route| {
                route.methods.contains(&method)
                    && matches_template(&route.template, &presented, matched.as_deref())
            })
    }

    #[must_use]
    pub fn is_unambiguous(path: &str) -> bool {
        path == "/" || segments(path.strip_suffix('/').unwrap_or(path)).is_some()
    }

    fn held_by<'a>(&'a self, roles: &'a [String]) -> impl Iterator<Item = &'a RestrictedRole> {
        self.0.iter().filter(move |restricted| {
            roles
                .iter()
                .any(|role| role.trim().eq_ignore_ascii_case(&restricted.name))
        })
    }
}

fn check_name(role: &str) -> Result<(), RestrictedRoleError> {
    let trimmed = role.trim();
    if trimmed.is_empty() {
        return Err(RestrictedRoleError::EmptyRole);
    }
    if trimmed.len() != role.len() {
        return Err(RestrictedRoleError::PaddedRole {
            role: role.to_owned(),
        });
    }
    if role.eq_ignore_ascii_case(BaseRoles::ADMIN) {
        return Err(RestrictedRoleError::AdminRole {
            role: role.to_owned(),
        });
    }
    Ok(())
}

fn compile_route(
    role: &str,
    route: &RestrictedRouteConfig,
) -> Result<RestrictedRoute, RestrictedRoleError> {
    if route.methods.is_empty() {
        return Err(RestrictedRoleError::NoMethods {
            role: role.to_owned(),
            path: route.path.clone(),
        });
    }
    let methods = route
        .methods
        .iter()
        .map(|method| {
            method
                .parse::<RouteVerb>()
                .map_err(|_unknown| RestrictedRoleError::UnknownMethod {
                    role: role.to_owned(),
                    path: route.path.clone(),
                    method: method.clone(),
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let template =
        compile_template(&route.path).map_err(|fault| RestrictedRoleError::MalformedTemplate {
            role: role.to_owned(),
            path: route.path.clone(),
            fault,
        })?;
    Ok(RestrictedRoute { methods, template })
}
