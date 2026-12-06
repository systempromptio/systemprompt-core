//! Mounts the admitted composition's route sets onto the server router.
//!
//! Every admitted route set is mounted through the enumerating mount
//! ([`mount_admitted`]), which first re-checks the whole handoff against the
//! kernel's reserved constants, so a route set reaches the router only with
//! a shape the conferral table lists for its owner. Each set is mounted on
//! the roles that serve its route group.
//!
//! Every composition route receives the process's one governance engine as
//! an axum extension: a route that enforces policy must charge the same
//! rate-limiter budget as the gateway. The same layer carries a
//! `ServicesRefresh` handle, so a console that authorises a caller by its own
//! rule can run the services refresh in-process. The routes that moved here
//! from the server's own mount (the webhook, the event streams, the
//! tool-execution lookup, the services-tree sync, the OAuth, SSO, session,
//! issue, public-link, document-folder, document, upload, live-page,
//! internal-link, public gateway session, managed consumer and admin API-key
//! routes, the admin CLI and services routes, the agent and MCP proxies with
//! their discovery documents, and the web-root sets of the well-known
//! documents and the passkey-link page) never carried either extension and are
//! placed without them; the content routes at the web root keep both.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::RouteMountError;
use super::mount_ctx::MountCtx;
use axum::{Extension, Router};
use systemprompt_extension::RouteGroup;
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::router::{ApiBase, BasePath, BaseRef, WebBase, full_path};
use systemprompt_governance::policy::GovernanceEngine;
use systemprompt_traits::{ConfigWatch, StartupEvent, StartupEventSender};

use crate::routes::services::ServicesRefresh;
use crate::services::middleware::mount_admitted;

const UNDECORATED_BASES: &[BaseRef] = &[
    BaseRef::Path(BasePath::Api(ApiBase::Webhook)),
    BaseRef::Path(BasePath::Api(ApiBase::Stream)),
    BaseRef::Path(BasePath::Api(ApiBase::McpExecutions)),
    BaseRef::Path(BasePath::Api(ApiBase::Sync)),
    BaseRef::Path(BasePath::Api(ApiBase::Oauth)),
    BaseRef::Path(BasePath::Api(ApiBase::Sso)),
    BaseRef::Path(BasePath::Api(ApiBase::CoreUsers)),
    BaseRef::Path(BasePath::Api(ApiBase::Issues)),
    BaseRef::Path(BasePath::Api(ApiBase::PublicDocumentLinks)),
    BaseRef::Path(BasePath::Api(ApiBase::DocumentFolders)),
    BaseRef::Path(BasePath::Api(ApiBase::Documents)),
    BaseRef::Path(BasePath::Api(ApiBase::Uploads)),
    BaseRef::Path(BasePath::Api(ApiBase::LivePages)),
    BaseRef::Path(BasePath::Api(ApiBase::InternalLinks)),
    BaseRef::Path(BasePath::Api(ApiBase::Consumer)),
    BaseRef::Path(BasePath::Api(ApiBase::ConsumerDevices)),
    BaseRef::Path(BasePath::Api(ApiBase::GatewayPublic)),
    BaseRef::Path(BasePath::Api(ApiBase::AdminApiKeys)),
    BaseRef::Path(BasePath::Api(ApiBase::AdminCli)),
    BaseRef::Path(BasePath::Api(ApiBase::AdminServices)),
    BaseRef::Path(BasePath::Api(ApiBase::Agents)),
    BaseRef::Path(BasePath::Api(ApiBase::Mcp)),
];

const UNDECORATED_AT: &[(BaseRef, RouteGroup)] = &[
    (
        BaseRef::Path(BasePath::Web(WebBase::Root)),
        RouteGroup::WellKnown,
    ),
    (
        BaseRef::Path(BasePath::Web(WebBase::Root)),
        RouteGroup::Oauth,
    ),
];

#[must_use]
pub fn carries_composition_extensions(base: BaseRef, group: RouteGroup) -> bool {
    !UNDECORATED_BASES.contains(&base) && !UNDECORATED_AT.contains(&(base, group))
}

pub(super) fn mount_extension_routes(
    router: Router,
    mount: &MountCtx<'_>,
    events: Option<&StartupEventSender>,
) -> Result<Router, RouteMountError> {
    let ctx = mount.ctx;
    let governance = ctx
        .kernel()
        .state()
        .get::<ConfigWatch<GovernanceEngine>>()?
        .clone();
    let services_refresh = ServicesRefresh::new(ctx)?;
    let decorate = |set: &AdmittedRouteSet, routes: Router| {
        if !carries_composition_extensions(set.set.base(), set.set.group()) {
            return routes;
        }
        routes
            .layer(Extension(governance.clone()))
            .layer(Extension(services_refresh.clone()))
    };
    let admitted = mount.composed.admitted;
    let router = mount_admitted(
        router,
        mount.composed,
        mount.layers,
        mount.serves,
        &decorate,
    )?;
    if let Some(tx) = events {
        for set in admitted.routes() {
            if !(mount.serves)(set.set.group()) {
                continue;
            }
            let auth_required = set.set.defs().iter().any(|def| {
                !def.spec
                    .policy
                    .permits(systemprompt_models::auth::UserType::Anon)
            });
            if tx
                .unbounded_send(StartupEvent::ExtensionRouteMounted {
                    name: set.owner.as_str().to_owned(),
                    path: full_path(set.set.base(), "/"),
                    auth_required,
                })
                .is_err()
            {
                tracing::debug!("Startup event receiver dropped");
            }
        }
    }
    Ok(router)
}
