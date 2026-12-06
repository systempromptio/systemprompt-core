//! The privileged route shape: a route shape only its owner may hold, as the
//! composition writes each member's row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use http::Method;

use crate::protection::{RateBudget, RateLimit, RouteGroup};
use crate::router::{Allowance, BaseRef, RouteShape};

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
