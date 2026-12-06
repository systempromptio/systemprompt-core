//! A gateway route claim, the routes built for it and who verifies their
//! gateway credential.
//!
//! Each def carries its own spec, so one declaration may hold routes under
//! more than one rate limit; each def's shape matches one gateway-route shape
//! its owner holds at the claim. A declaration's routes sit behind the
//! kernel's gateway verifier unless it is declared handler-verified, which
//! only a core member's declaration at the own-prefixes claim may be, and only
//! when every route's policy is the gateway credential verified by its
//! handler.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::{BaseRef, GatewayPath};
use super::set::RouteSet;
use crate::authz::{AuthzPolicy, HandlerVerifier};

/// Who verifies the gateway credential a gateway route's request presents.
///
/// `Kernel` places every route behind the kernel's gateway verifier, which
/// authenticates the bearer and stamps the caller's principal before the
/// handler runs. `Handler` leaves the credential to the route's own handler,
/// as the built-in inference and bridge credential routes read it; admission
/// and the kernel re-check refuse it anywhere but a core member's
/// own-prefixes claim, and whenever a route's policy is anything but
/// `AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GatewayVerification {
    Kernel,
    Handler,
}

/// A gateway route claim: the routes built by [`RouteSet::gateway`], whose
/// gateway path is the claim's path.
#[derive(Debug)]
pub struct GatewayRouteDecl {
    pub router: RouteSet,
    verification: GatewayVerification,
}

impl GatewayRouteDecl {
    #[must_use]
    pub const fn new(router: RouteSet) -> Self {
        Self {
            router,
            verification: GatewayVerification::Kernel,
        }
    }

    #[must_use]
    pub const fn verified_by_handler(mut self) -> Self {
        self.verification = GatewayVerification::Handler;
        self
    }

    #[must_use]
    pub const fn verification(&self) -> GatewayVerification {
        self.verification
    }

    #[must_use]
    pub fn handler_verification_unbacked(&self) -> bool {
        self.verification == GatewayVerification::Handler
            && self.router.defs().iter().any(|def| {
                def.spec.policy != AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential)
            })
    }

    #[must_use]
    pub const fn path(&self) -> Option<GatewayPath> {
        match self.router.base() {
            BaseRef::Gateway(path) => Some(path),
            BaseRef::Path(_) => None,
        }
    }
}
