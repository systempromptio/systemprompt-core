//! The typed refusals a route declaration can meet at mount.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::{LoaderError, ProtectionLayer, RouteGroup, SharedRateScope};

use systemprompt_extension::router::{
    Allowance, BasePath, BaseRef, NamedBodyLimit, ProvidedValue, RouteMethod,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_provider_contracts::MissingDependency;

#[derive(Debug, thiserror::Error)]
pub enum MountError {
    #[error("route group at '{base_path}' declares a policy that admits no caller type")]
    NoAdmittedCaller { base_path: &'static str },

    #[error(
        "route group at '{base_path}' declares a bearer window but the server has no bearer \
         extractor"
    )]
    BearerWindowUnavailable { base_path: &'static str },

    #[error(
        "route group at '{base_path}' declares the {layer:?} protection layer but the server has \
         no guard for it"
    )]
    GuardUnavailable {
        base_path: &'static str,
        layer: ProtectionLayer,
    },

    #[error(
        "route group at '{base_path}' pairs the public context with a policy that does not admit \
         anonymous callers, so no request can reach it"
    )]
    IncoherentContext { base_path: &'static str },

    #[error(
        "route group at '{base_path}' pairs a handler-verified policy with a context middleware, \
         or the handler-resolved context with a gated policy"
    )]
    IncoherentHandlerVerification { base_path: &'static str },

    #[error(
        "route group at '{base_path}' declares a {declared}-byte body limit above the profile \
         ceiling that no core allowance names for that base path"
    )]
    UnlistedBodyExemption {
        base_path: &'static str,
        declared: usize,
    },

    #[error("route group at '{base_path}' could not build its rate limit")]
    RateLimit {
        base_path: &'static str,
        #[source]
        source: Box<LoaderError>,
    },

    #[error("privileged shape at {base:?} not listed in the reservation table")]
    UnlistedPrivilege { base: BaseRef, allowance: Allowance },

    #[error("privilege at {base:?} held by {owner}, listed for {expected}")]
    PrivilegeOwnerMismatch {
        base: BaseRef,
        owner: ExtensionId,
        expected: &'static str,
    },

    #[error("route set at {0:?} is not a path route set")]
    RouteSetKind(BaseRef),

    #[error("route set at {base:?} has an invalid base")]
    InvalidBase {
        base: BasePath,
        #[source]
        source: systemprompt_extension::ContributionError,
    },

    #[error("route under reserved prefix {0}")]
    ReservedPrefix(&'static str),

    #[error("gateway route shadows built-in {0}")]
    GatewayShadowsBuiltin(&'static str),

    #[error("gateway route {path} lies under built-in gateway prefix {builtin}")]
    GatewayRouteUnderBuiltin { path: String, builtin: &'static str },

    #[error("gateway route {path} lies outside its claimed gateway path {claimed}")]
    GatewayRouteOutsideClaim { path: String, claimed: &'static str },

    #[error(
        "gateway route of {owner} selects a protection layer, token gate, response contract or \
         step-up, waits on a provided value, draws on a shared rate scope, or declares a named \
         body limit or the unthrottled rate without core standing"
    )]
    GatewayRouteSelection { owner: ExtensionId },

    #[error(
        "gateway route of {owner} declares at the own-prefixes claim, which the kernel refuses \
         until the gateway can confine and verify such a route"
    )]
    OwnPrefixesRefused { owner: ExtensionId },

    #[error("service nested at {base:?} by {owner}, which holds no plain install standing there")]
    ServiceNotAdmitted { base: BasePath, owner: ExtensionId },

    #[error("the web root fallback is held by the {held:?} group; {claimed:?} claims it too")]
    SecondRootFallback {
        held: RouteGroup,
        claimed: RouteGroup,
    },

    #[error("route {method} {path} declared twice")]
    RouteConflict { method: RouteMethod, path: String },

    #[error(
        "route {method} {path} declares a {declared}-byte body limit; a route's own limit is \
         1 to {ceiling} bytes (server.max_route_body_bytes)"
    )]
    RouteBodyLimit {
        method: RouteMethod,
        path: String,
        declared: usize,
        ceiling: usize,
    },

    #[error(
        "route set at {base:?} of {owner} selects a protection layer, token gate, response \
         contract, step-up, provided-value condition, named body limit or the unthrottled rate, \
         which only a core member may select"
    )]
    SelectionByInstall { base: BasePath, owner: ExtensionId },

    #[error(
        "route set at {base:?} of {owner} selects a protection layer, token gate, response \
         contract, step-up, provided-value condition, named body limit or the unthrottled rate at \
         a base it does not hold"
    )]
    SelectionOnUnownedBase { base: BasePath, owner: ExtensionId },

    #[error(
        "route set at {base:?} of {owner} declares a token gate that a route's handler-verified \
         policy does not name"
    )]
    TokenGateMismatch { base: BasePath, owner: ExtensionId },

    #[error(
        "route set at {base:?} of {owner} waits on the {value:?} value, whose conferral row it \
         does not hold"
    )]
    ConditionRowUnheld {
        base: BasePath,
        owner: ExtensionId,
        value: ProvidedValue,
    },

    #[error(
        "route set at {base:?} of {owner} draws on the {scope:?} shared rate scope, whose anchor \
         base it does not hold"
    )]
    SharedRateScopeForeign {
        base: BasePath,
        owner: ExtensionId,
        scope: SharedRateScope,
    },

    #[error("route {path} declares a token gate the set's state does not build")]
    TokenGateUnbound { path: String },

    #[error("route {path} declares a response contract the set's state does not build")]
    ContractUnbound { path: String },

    #[error("route {path} declares the {limit:?} body limit, which its set does not resolve")]
    NamedBodyLimitUnresolved { limit: NamedBodyLimit, path: String },

    #[error("dependency resolution failed")]
    Resolve(#[from] MissingDependency),
}
