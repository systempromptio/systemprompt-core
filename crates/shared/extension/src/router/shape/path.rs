//! A declared route's path and the route it names.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::validate::{route_path_is_valid, trailing_slash_literal};
use super::{OperationSpec, RouteMethod, RouteSpec};
use crate::contribute::ContributionError;

/// A route path relative to its base, validated when declared.
///
/// A literal path may end in `/` (`/.well-known/openid-configuration/`): it
/// is its own exact route, distinct from the slashless form, and only a core
/// member declares one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoutePath(&'static str);

impl RoutePath {
    pub fn parse(path: &'static str) -> Result<Self, ContributionError> {
        if route_path_is_valid(path, true) || trailing_slash_literal(path) {
            Ok(Self(path))
        } else {
            Err(ContributionError::InvalidPath(path))
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    #[must_use]
    pub fn is_service_prefix(self) -> bool {
        self.0 != "/" && !self.has_trailing_slash() && !self.is_parameterised()
    }

    #[must_use]
    pub fn is_parameterised(self) -> bool {
        self.0.contains(['{', '}', '*'])
    }

    #[must_use]
    pub fn has_trailing_slash(self) -> bool {
        self.0 != "/" && self.0.ends_with('/')
    }
}

/// One declared route: method, path relative to the base, spec and optional
/// operation schemas.
#[derive(Debug, Clone)]
pub struct RouteDef {
    pub method: RouteMethod,
    pub path: RoutePath,
    pub spec: RouteSpec,
    pub openapi: Option<OperationSpec>,
}

impl RouteDef {
    #[must_use]
    pub fn is_service(&self) -> bool {
        matches!(self.method, RouteMethod::Any) && self.path.is_service_prefix()
    }

    #[must_use]
    pub fn is_every_method(&self) -> bool {
        matches!(self.method, RouteMethod::Any) && self.path.is_parameterised()
    }

    #[must_use]
    pub fn is_core_only_form(&self) -> bool {
        self.is_every_method() || self.path.has_trailing_slash()
    }
}
