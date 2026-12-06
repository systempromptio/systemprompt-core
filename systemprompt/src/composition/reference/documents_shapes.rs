//! The `documents` member's route shape.
//!
//! At `/api/v1/internal/links`: the internal link route handler-verified by
//! the MCP hop token with no router rate limit (its handler charges the
//! content subject rate once it has verified the hop), in the internal-links
//! role group.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::PrivilegedShape;
use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind, HandlerVerifier, RateLimit, RouteGroup};

use super::core_id::CoreId;
use super::parts::{limits, shape};

pub(super) const SHAPES: &[PrivilegedShape] = &[PrivilegedShape {
    owner: CoreId::Documents.id(),
    base: BaseRef::Path(BasePath::Api(ApiBase::InternalLinks)),
    group: RouteGroup::InternalLinks,
    allowance: Allowance::HandlerVerified(HandlerVerifier::McpHopToken),
    shape: shape(
        AuthzPolicy::handler_verified(HandlerVerifier::McpHopToken),
        ContextKind::HandlerResolved,
        limits(RateLimit::unthrottled()),
    ),
    routes: None,
}];
