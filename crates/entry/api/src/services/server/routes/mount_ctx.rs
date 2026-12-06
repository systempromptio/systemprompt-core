//! What every route mount in this module tree shares.
//!
//! [`MountCtx`] carries the built context, the server's enforcement
//! primitives, the role's group filter and the admitted composition. The
//! kernel's own routes (the probes, the health and discovery documents and the
//! detailed health surface) are [`KernelRoutes`] declarations built with
//! [`declare`] and mounted through the one declaration mount in
//! `services::middleware::mount`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use systemprompt_extension::{AuthzPolicy, ContextKind, RouteGroup};
use systemprompt_runtime::AppContext;

use crate::services::middleware::{KernelRoutes, MountError, MountLayers, mount};

pub(super) struct MountCtx<'a> {
    pub ctx: &'a AppContext,
    pub layers: &'a MountLayers,
    pub serves: &'a dyn Fn(RouteGroup) -> bool,
    pub composed: Composed<'a>,
}

/// The admitted composition and the kernel its route sets resolve against.
#[derive(Debug, Clone, Copy)]
pub struct Composed<'a> {
    pub admitted: &'a systemprompt_extension::Admitted,
    pub kernel: &'a systemprompt_runtime::Kernel,
}

impl MountCtx<'_> {
    pub(super) fn mount(&self, tree: Router, declared: KernelRoutes) -> Result<Router, MountError> {
        mount(tree, declared, self.layers, self.serves)
    }
}

pub(super) const fn declare(
    router: Router,
    base_path: &'static str,
    policy: AuthzPolicy,
    context: ContextKind,
    group: RouteGroup,
) -> KernelRoutes {
    KernelRoutes::new(router, base_path, policy, context).in_group(group)
}
