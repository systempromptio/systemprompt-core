//! The closed vocabulary a route set selects beyond its per-route specs: the
//! two-tier token gate, the response contract, the mount conditions, the named
//! body limits and the per-route step-up.
//!
//! Each is a kernel word: a member selects one, the API mount decides where
//! it sits. A token gate admits a request that presents the named
//! handler-verified token before it meets the inner user gate; the gate's
//! verification is the member's own request middleware, which the kernel
//! layers between the inner user protection and the outer handler-verified
//! protection. A response contract is the member's response normaliser, a
//! request middleware the kernel layers outside every protection layer.
//! Neither receives a router, so neither can add or remove a route. A mount
//! condition withholds the whole set when the kernel finds it unmet; a build
//! feature condition names a feature of the API server itself, and withholds
//! the set from a server built without it. A feature of the member's own crate
//! is not a condition: the member's `#[cfg]` decides whether it contributes the
//! set at all. A provided-value condition names a value the kernel cannot
//! name by type: the composition binds the word to a sealed conferral row, and
//! the set is mounted only while that row's value is provided. A named body
//! limit is resolved when the set is mounted, from the set's own state, and the
//! declaration carries its name rather than a number. A step-up is selected
//! per route: the kernel applies the RFC 9470 recent sign-in check innermost on
//! that route, with the window the word names read from the profile. A subject
//! rate names the per-subject budget a set's handlers charge once they have
//! verified the credential they key it by; the kernel builds the limiter. A
//! gateway-operations condition withholds the set while no member provides the
//! gateway operations.
//!
//! The labels are the cells the route-table projection prints.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::authz::{AuthzPolicy, HandlerVerifier};
use crate::protection::{ContextKind, RateBudget};

/// A two-tier gate: a request presenting `verifier`'s token is admitted by
/// the outer handler-verified protection, and every other request meets the
/// user policy with `context`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenGateDecl {
    pub verifier: HandlerVerifier,
    pub context: ContextKind,
}

impl TokenGateDecl {
    #[must_use]
    pub const fn user(verifier: HandlerVerifier, context: ContextKind) -> Self {
        Self { verifier, context }
    }

    #[must_use]
    pub const fn policy() -> AuthzPolicy {
        AuthzPolicy::user()
    }

    #[must_use]
    pub fn label(self) -> String {
        format!("token-gate:handler_verified({:?})>user", self.verifier)
    }
}

/// A response normaliser the kernel places outside every protection layer of
/// a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResponseContract {
    ManagedConsumer,
}

/// A build feature of the API server a set is mounted under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuildFeature {
    Bridge,
    Otel,
}

/// A member value a set's mount waits on, bound by the composition to the
/// sealed conferral row that carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProvidedValue {
    LivePages,
    ConsumerCatalog,
}

impl ProvidedValue {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LivePages => "live-pages",
            Self::ConsumerCatalog => "consumer-catalog",
        }
    }
}

/// A condition the API mount evaluates before it mounts a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteCondition {
    DocumentsEnabled,
    McpProxyBackends,
    Feature(BuildFeature),
    Provided(ProvidedValue),
    GatewayOperations,
    TokenRevocations,
}

impl RouteCondition {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DocumentsEnabled => "files.documents.enabled",
            Self::McpProxyBackends => "mcp-proxy-backends",
            Self::Feature(BuildFeature::Bridge) => "feature:bridge",
            Self::Feature(BuildFeature::Otel) => "feature:otel",
            Self::Provided(ProvidedValue::LivePages) => "provided:live-pages",
            Self::Provided(ProvidedValue::ConsumerCatalog) => "provided:consumer-catalog",
            Self::GatewayOperations => "gateway-operations",
            Self::TokenRevocations => "token-revocations",
        }
    }
}

/// A body ceiling read from configuration when its set is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedBodyLimit {
    DocumentContent,
    UploadPart,
    DriveUpload,
    LivePage,
}

impl NamedBodyLimit {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DocumentContent => "DocumentsState::max_body_bytes",
            Self::UploadPart => "uploads.part_size_bytes+PART_BODY_SLACK(64KiB)",
            Self::DriveUpload => "documents::body_limit(max_upload_bytes+64KiB)",
            Self::LivePage => "live_pages::MAX_BODY_BYTES(4MiB)",
        }
    }
}

/// The per-subject budget a set's handlers charge after verifying their own
/// credential.
///
/// The API mount builds one limiter per set from the profile rate the word
/// names and hands it to every route of the set as a `SubjectChargeHandle`
/// request extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubjectRate {
    Content,
}

impl SubjectRate {
    #[must_use]
    pub const fn budget(self) -> RateBudget {
        match self {
            Self::Content => RateBudget::Content,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Content => "subject_throttle(content_per_second)",
        }
    }
}

/// The profile window a step-up reads its maximum sign-in age from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepUpWindow {
    UiSession,
}

/// A per-route step-up the API mount applies innermost on the route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepUp {
    RecentSignIn(StepUpWindow),
}

impl StepUp {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RecentSignIn(StepUpWindow::UiSession) => {
                "step-up:recent-sign-in(ui_session.step_up_max_age_secs)"
            },
        }
    }
}
