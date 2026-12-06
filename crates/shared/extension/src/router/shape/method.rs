//! The method a declared route answers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// The method a declared route answers.
///
/// [`RouteMethod::Any`] at a literal path marks a service def, one opaque
/// entry `ANY {path}/*`: it answers every method on every path under its
/// prefix, carries no operation schemas, and is admitted only for an install
/// at an unreserved extension base or the web root. At a parameterised path it
/// marks an every-method route: every method on exactly the requests its
/// pattern matches, admitted only for a core member whose own non-exact row
/// holds the whole subtree below the pattern's literal head.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RouteMethod {
    One(http::Method),
    Any,
}

impl std::fmt::Display for RouteMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::One(method) => method.fmt(f),
            Self::Any => f.write_str("ANY"),
        }
    }
}

impl PartialEq<http::Method> for RouteMethod {
    fn eq(&self, other: &http::Method) -> bool {
        matches!(self, Self::One(method) if method == other)
    }
}

impl PartialEq<RouteMethod> for http::Method {
    fn eq(&self, other: &RouteMethod) -> bool {
        other == self
    }
}
