//! `systemprompt-gateway` — the AI gateway: a protocol-translating proxy in
//! front of upstream LLM providers.
//!
//! Inbound requests in one wire protocol (Anthropic Messages, `OpenAI` Chat
//! Completions and Responses) are parsed into a canonical form, dispatched to
//! an upstream provider via the [`protocol`] adapters, and rendered back in the
//! caller's protocol. [`GatewayService`] orchestrates the flow; supporting
//! modules cover gateway [`policies`] (the declarative spec, its
//! `gateway_policies` config plane, resolution, and the safety-scanner,
//! route-selector and
//! system-prompt-override extension contracts), [`quota`] enforcement, usage
//! [`captures`], [`pricing`], the upstream and safety-scanner [`registry`],
//! remote [`image_fetch`], the streaming [`stream_tap`], and the [`audit`]
//! trail with its encrypted settlement journal.
//!
//! Core services call models through the in-process [`client`], which enters
//! the same pipeline as a service principal.
//!
//! The crate owns no HTTP surface: `systemprompt-api` mounts the gateway
//! routes and calls into [`GatewayService`] with the repositories bundled in
//! [`GatewayRepositories`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![forbid(unsafe_code)]
#[doc(hidden)]
pub use ::inventory as __inventory;

pub mod artifact_scanner;
pub mod audit;
pub mod captures;
pub mod client;
pub mod error;
pub mod extension;
pub mod image_fetch;
pub mod parse;
pub mod policies;
pub mod pricing;
pub mod protocol;
pub mod quota;
pub mod registry;
pub mod repository;
pub mod routing;
pub mod service;
pub mod signature_cache;
pub mod stream_tap;

pub use artifact_scanner::GatewayArtifactScanner;
pub use audit::metrics::{
    GATEWAY_OVERHEAD_SECONDS, GATEWAY_UPSTREAM_DURATION_SECONDS, OVERHEAD_BUCKETS, UPSTREAM_BUCKETS,
};
pub use audit::phases::{
    GATEWAY_PHASE_SECONDS, GATEWAY_STREAMS_IN_FLIGHT, GatewayPhase, PHASE_BUCKETS, StreamInFlight,
};
pub use audit::{GatewayAudit, GatewayRequestContext};
pub use captures::CapturedToolUse;
pub use error::{GatewayAuditError, GatewayAuditResult};
pub use policies::{
    CATEGORY_SCANNER_FAILURE, CalendarPeriod, Finding, FindingSpan, GATEWAY_POLICIES_FILE,
    GATEWAY_POLICIES_PLANE, GatewayPoliciesPlane, GatewayPolicyConfig, GatewayPolicyEntry,
    GatewayPolicyError, GatewayPolicySpec, HeuristicConfig, HeuristicScanner, NullScanner,
    OverrideAction, OverrideContext, OverrideContextBuilder, OverrideError, OverridePolicy,
    OverrideResolution, OverrideSource, PHASE_REQUEST, PHASE_REQUEST_HISTORY, PHASE_RESPONSE,
    PartReplacement, PolicyResolver, PolicyUnavailable, QuotaWindow, RouteSelector,
    RouteSelectorChain, RouteSelectorError, RouteSelectorRegistration, SafetyConfig,
    SafetyHistoryMode, SafetyScanner, SafetyScannerRegistration, ScanError, ScannerFactory,
    ScannerFailMode, ScannerSettings, Severity, SystemPromptOverride,
    SystemPromptOverrideRegistration, WindowSpan,
};
pub use protocol::{
    CanonicalEvent, CanonicalRequest, CanonicalResponse, InboundAdapter, OutboundAdapter,
    OutboundAdapterRegistration, OutboundCtx, OutboundOutcome,
};
pub use registry::{
    GatewayEngines, GatewayEnginesError, GatewayUpstreamRegistry, SafetyScannerRegistry,
};
pub use repository::{GatewayHandles, GatewayRepositories};
pub use routing::{RouteResolution, RouteSource, resolve_route};
pub use service::{DispatchInputs, GatewayService, REQUEST_ID_HEADER};
#[doc(hidden)]
pub use systemprompt_extension::ExtensionContext as __ExtensionContext;
