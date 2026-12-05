//! A gateway route claim and the routes built for it.
//!
//! Each def carries its own spec, so one declaration may hold routes under
//! more than one rate limit; each def's shape matches one gateway-route shape
//! its owner holds at the claim.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::{BaseRef, GatewayPath};
use super::set::RouteSet;

/// A gateway route claim: the routes built by [`RouteSet::gateway`], whose
/// gateway path is the claim's path.
#[derive(Debug)]
pub struct GatewayRouteDecl {
    pub router: RouteSet,
}

impl GatewayRouteDecl {
    #[must_use]
    pub const fn new(router: RouteSet) -> Self {
        Self { router }
    }

    #[must_use]
    pub const fn path(&self) -> Option<GatewayPath> {
        match self.router.base() {
            BaseRef::Gateway(path) => Some(path),
            BaseRef::Path(_) => None,
        }
    }
}
