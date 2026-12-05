//! Mounts for the route groups that sit behind a cargo feature: the managed
//! consumer routes of the `bridge` feature.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use systemprompt_extension::router::DynConsumerCatalog;

use super::{RouteMountError, protocol};

pub(super) fn mount_feature_routes(
    router: Router,
    mount: &protocol::MountCtx<'_>,
    consumer_catalog: Option<DynConsumerCatalog>,
) -> Result<Router, RouteMountError> {
    if !(mount.serves)(systemprompt_extension::RouteGroup::Managed) {
        return Ok(router);
    }
    let Some(catalog) = consumer_catalog else {
        tracing::info!(
            reason = "no_consumer_catalogue",
            "managed consumer routes not mounted"
        );
        return Ok(router);
    };
    super::managed::mount(router, mount, catalog)
}
