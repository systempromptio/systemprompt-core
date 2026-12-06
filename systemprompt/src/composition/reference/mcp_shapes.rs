//! The `mcp-http` member's shapes at `/api/v1/mcp`: the MCP proxy and its
//! discovery document.
//!
//! The proxy routes defer to their handler (the OAuth challenge) with the MCP
//! context, the default body limit and the shared `mcp` proxy scope; the
//! discovery document is pinned to a public, unthrottled `GET /`. The
//! registry and the tool-execution lookup are listed with the shapes every
//! composition has.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateLimit, RouteGroup, SharedRateScope};

use super::core_id::CoreId;
use super::parts::{limits, shape};

pub(crate) const MCP_DISCOVERY_ROUTES: &[RoutePin] = &[(Method::GET, "/")];

pub(super) const SHAPES: &[PrivilegedShape] = &[
    PrivilegedShape {
        owner: CoreId::McpHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Mcp)),
        group: RouteGroup::McpAndStream,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::deferred_to_handler(),
            ContextKind::Mcp,
            limits(RateLimit::shared(SharedRateScope::McpProxy)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::McpHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Mcp)),
        group: RouteGroup::Discovery,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::unthrottled()),
        ),
        routes: Some(MCP_DISCOVERY_ROUTES),
    },
];
