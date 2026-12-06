//! The scheduler's admin route sets materialised with the kernel's resolution
//! scoped to the scheduler, the caller's request context layered in as the
//! mount's user protection inserts it.

use axum::{Extension, Router};
use systemprompt_extension::StandingTag;
use systemprompt_extension::router::RouteSet;
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::RequestContext;
use systemprompt_runtime::AppContext;

pub(crate) fn scheduler_routes(ctx: &AppContext, set: RouteSet, caller: RequestContext) -> Router {
    set.materialize(&ctx.kernel().route_scoped(
        &ExtensionId::new("scheduler"),
        StandingTag::Core,
        &[],
    ))
    .expect("the scheduler's route scope holds the set's state")
    .into_iter()
    .fold(Router::new(), Router::merge)
    .layer(Extension(caller))
}
