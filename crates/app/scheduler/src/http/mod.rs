//! The scheduler's admin HTTP surface: the CLI gateway at `/api/v1/admin/cli`
//! ([`cli`]) and the services-bundle status and refresh at
//! `/api/v1/admin/services` ([`services`]).
//!
//! Both sets are behind the admin gate with a user context under the shared
//! `admin` rate scope, the scope the `identity-http` member's API-key set at
//! `/api/v1/admin/api-keys` draws on, so a caller has one admin budget across
//! the three. Both sets mount only while the `oauth` member's tokens exist
//! (`RouteCondition::TokenRevocations`): a composition without `oauth` boots
//! with the scheduler and answers 404 at both bases. The services routes read
//! the kernel's sealed
//! [`ServicesRefreshAuthority`](systemprompt_runtime::services_refresh::ServicesRefreshAuthority),
//! conferred on the scheduler under the `services-refresh` row; the one route
//! that may ask it for a restart, `POST /refresh?restart=true`, sits behind
//! the same admin gate. The CLI route reads no kernel value.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod cli;
pub mod services;

use systemprompt_extension::router::{BodyLimit, RouteLimits, RouteSet, RouteSpec};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateLimit, SharedRateScope};

pub use cli::{AdminCliState, CliBinaryPath, cli_routes_with};
pub use services::{AdminServicesState, RefreshQuery, services_routes};

const ADMIN: RouteSpec = RouteSpec::new(
    AuthzPolicy::admin(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::Admin),
        body: BodyLimit::Default,
    },
);

#[must_use]
pub fn cli_routes() -> RouteSet {
    cli_routes_with(CliBinaryPath::default())
}
