//! A gateway route claim and the routes built for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::{BaseRef, GatewayPath};
use super::set::RouteSet;
use super::shape::RouteLimits;

/// A gateway route claim: its limits and the routes built by
/// [`RouteSet::gateway`], whose gateway path is the claim's path.
#[derive(Debug)]
pub struct GatewayRouteDecl {
    pub limits: RouteLimits,
    pub router: RouteSet,
}

impl GatewayRouteDecl {
    #[must_use]
    pub const fn path(&self) -> Option<GatewayPath> {
        match self.router.base() {
            BaseRef::Gateway(path) => Some(path),
            BaseRef::Path(_) => None,
        }
    }
}
