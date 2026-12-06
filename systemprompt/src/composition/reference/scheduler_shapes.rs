//! The `scheduler` member's route shapes.
//!
//! The admin CLI gateway at `/api/v1/admin/cli` and the services-bundle status
//! and refresh at `/api/v1/admin/services` are both behind the admin gate with
//! a user context under the shared `admin` rate scope. The admin CLI shape is
//! pinned to `POST /`, the one path its exact reservation holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateLimit, RouteGroup, SharedRateScope};

use super::core_id::CoreId;
use super::parts::{limits, shape};

const ADMIN_CLI_ROUTES: &[RoutePin] = &[(Method::POST, "/")];

const fn admin(base: ApiBase, routes: Option<&'static [RoutePin]>) -> PrivilegedShape {
    PrivilegedShape {
        owner: CoreId::Scheduler.id(),
        base: BaseRef::Path(BasePath::Api(base)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::admin(),
            ContextKind::User,
            limits(RateLimit::shared(SharedRateScope::Admin)),
        ),
        routes,
    }
}

pub(super) const SHAPES: &[PrivilegedShape] = &[
    admin(ApiBase::AdminCli, Some(ADMIN_CLI_ROUTES)),
    admin(ApiBase::AdminServices, None),
];
