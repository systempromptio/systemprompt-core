//! The constructors the privileged route shapes are written with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::router::{BodyLimit, RouteLimits, RouteShape};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateLimit};

pub(super) const fn limits(rate: RateLimit) -> RouteLimits {
    RouteLimits {
        rate,
        body: BodyLimit::Default,
    }
}

pub(super) const fn shape(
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
