//! The privileged route shape and the kernel's own one: the agent proxy's
//! body limit at the agents base.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use http::Method;

use super::KERNEL_OWNER;
use crate::authz::AuthzPolicy;
use crate::protection::{ContextKind, RateBudget, RateLimit, RouteGroup};
use crate::router::{Allowance, ApiBase, BasePath, BaseRef, BodyLimit, RouteLimits, RouteShape};

/// A route a privileged shape pins: its method and its path below the base.
pub type RoutePin = (Method, &'static str);

pub const AGENTS_RATE: RateLimit = RateLimit::new("agents", RateBudget::Agents);

/// One route shape only its owner may hold.
///
/// The owner is an extension id, as on a reserved path.
#[derive(Debug, Clone, Copy)]
pub struct PrivilegedShape {
    pub owner: &'static str,
    pub base: BaseRef,
    pub group: RouteGroup,
    pub allowance: Allowance,
    pub shape: RouteShape,
    pub routes: Option<&'static [RoutePin]>,
}

pub const KERNEL_SHAPES: &[PrivilegedShape] = &[PrivilegedShape {
    owner: KERNEL_OWNER,
    base: BaseRef::Path(BasePath::Api(ApiBase::Agents)),
    group: RouteGroup::Agent,
    allowance: Allowance::BodyLimit,
    shape: RouteShape {
        policy: AuthzPolicy::authenticated(),
        context: ContextKind::A2a,
        limits: RouteLimits {
            rate: AGENTS_RATE,
            body: BodyLimit::Agent,
        },
    },
    routes: None,
}];
