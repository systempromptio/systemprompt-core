//! Route declarations: where a member's routes mount and the shape each one
//! carries.
//!
//! The value types — [`BasePath`], [`RouteSpec`], [`RouteShape`],
//! [`Allowance`], [`GatewayPath`] — are axum-free and always compiled, because
//! the kernel's privileged-shape constants name them. With the `router`
//! feature, a member builds a [`RouteSet`] at one base from typed handlers and
//! hands it to `Contributions::routes`; the HTTP error, content-negotiation
//! and server-sent-event helpers a capability's handlers use live here too,
//! so no capability entry crate depends on the API server.
//!
//! A base is a closed enum of `ApiPaths` constants. The one open variant,
//! [`ApiBase::Extension`], is validated when the set is built: it starts with
//! `/api/`, is a well-formed route path, and neither lies under nor covers
//! any of the kernel's reserved paths
//! ([`KERNEL_PATHS`](crate::reserved::KERNEL_PATHS)); the composition and the
//! API mount refuse one under or covering any row of the composition's table.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "router")]
mod agent_catalog;
mod base_ref;
#[cfg(feature = "router")]
mod body;
#[cfg(feature = "router")]
mod capability;
#[cfg(feature = "router")]
mod consumer_catalog;
mod decl;
#[cfg(feature = "router")]
mod fallback;
#[cfg(feature = "router")]
mod files_surface;
#[cfg(feature = "router")]
mod gateway_decl;
mod gateway_def;
#[cfg(feature = "router")]
mod gateway_surface;
mod held;
#[cfg(feature = "router")]
mod http_error;
#[cfg(feature = "router")]
mod negotiation;
mod overlap;
mod principal;
#[cfg(feature = "router")]
mod proxy_backend;
#[cfg(feature = "router")]
mod proxy_engine;
#[cfg(feature = "router")]
pub mod role_hold;
#[cfg(feature = "router")]
mod set;
mod shape;
#[cfg(feature = "router")]
mod sse;
#[cfg(feature = "router")]
mod step_up;

#[cfg(feature = "router")]
pub use agent_catalog::{AgentCatalog, DynAgentCatalog};
pub use base_ref::{BaseRef, GatewayPath};
#[cfg(feature = "router")]
pub use body::{BodyReadError, read_body_bounded, read_request_bounded};
#[cfg(feature = "router")]
pub use capability::{IntoApiError, capability_response};
#[cfg(feature = "router")]
pub use consumer_catalog::{ConsumerCatalog, DynConsumerCatalog};
pub use decl::{
    BuildFeature, NamedBodyLimit, ProvidedValue, ResponseContract, RouteCondition, StepUp,
    StepUpWindow, SubjectRate, TokenGateDecl,
};
#[cfg(feature = "router")]
pub use fallback::SiteFallback;
#[cfg(feature = "router")]
pub use files_surface::{
    ChargeRefused, ClientIpResolver, DocumentsKernel, DynDocumentsKernel, DynSubjectCharge,
    FilesSurfaceError, SubjectCharge, SubjectChargeHandle,
};
#[cfg(feature = "router")]
pub use gateway_decl::{GatewayRouteDecl, GatewayVerification};
pub use gateway_def::{GatewayDefRefusal, refused_gateway_def, refused_own_prefix_def};
#[cfg(feature = "router")]
pub use gateway_surface::{
    DynGatewayKeyPurposes, DynGatewayOperations, GatewayKeyPurposes, GatewayOperations,
    GatewayOperationsError, GatewaySurfaceError,
};
pub use held::{
    ScopeAnchor, foreign_rate_scope, holds_base, holds_parameter_subtrees, holds_routes,
    shared_scope_anchor, unheld_condition,
};
#[cfg(feature = "router")]
pub use http_error::{ApiHttpError, unreadable_body};
#[cfg(feature = "router")]
pub use negotiation::{
    AcceptedFormat, AcceptedMediaType, content_negotiation_middleware, parse_accept_header,
};
pub use overlap::{
    RouteOverlap, first_overlap, full_path, path_covers, refused_reservation, reserved_answering,
    reserved_below, shadows_reserved_literal,
};
pub use principal::{
    CredentialAccounts, DeviceCredentials, DynCredentialAccounts, DynDeviceCredentials,
    DynPersonalCredentialNames, GatewayPrincipal, PersonalCredentialNames,
};
#[cfg(feature = "router")]
pub use proxy_backend::{
    CallAudit, DynProxyBackendResolver, ExternalUpstream, GovernedToolCall, ProxiedCallGovernor,
    ProxyBackendError, ProxyBackendResolver, ProxyBodyStream,
};
#[cfg(feature = "router")]
pub use proxy_engine::{
    AgentProxyEngine, MCP_AUTHORIZATION_SERVER, MCP_PROTECTED_RESOURCE, McpProxyEngine,
    ProxyEngine, ProxyFuture,
};
#[cfg(feature = "router")]
pub use set::{
    RequestWrap, RouteSet, RouteSetBuilder, SetWraps, TokenMark, UploadTokenMark, VerifiedMark,
    WrapFuture,
};
pub use shape::{
    Allowance, ApiBase, BasePath, BodyLimit, OperationSpec, RouteDef, RouteLimits, RouteMethod,
    RoutePath, RouteShape, RouteSpec, TypedSpec, WebBase, reserved_prefix_of,
};
#[cfg(feature = "router")]
pub use sse::{
    HEARTBEAT_INTERVAL, HEARTBEAT_JSON, frame_event, sse_response, standard_keep_alive,
    subscription_refused,
};

#[cfg(feature = "router")]
pub use step_up::require_recent_sign_in;

#[cfg(feature = "router")]
#[doc(hidden)]
pub use axum::response::{IntoResponse as __IntoResponse, Response as __Response};
