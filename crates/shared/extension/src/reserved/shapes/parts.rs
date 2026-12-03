//! The constructors the privileged route shapes are written with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::authz::AuthzPolicy;
use crate::protection::{ContextKind, RateLimit};
use crate::router::{BodyLimit, RouteLimits, RouteShape};

pub(in crate::reserved) const fn limits(rate: RateLimit) -> RouteLimits {
    RouteLimits {
        rate,
        body: BodyLimit::Default,
    }
}

pub(in crate::reserved) const fn shape(
    policy: AuthzPolicy,
    context: ContextKind,
    limits: RouteLimits,
) -> RouteShape {
    RouteShape {
        policy,
        context,
        limits,
    }
}
