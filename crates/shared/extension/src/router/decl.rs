//! The closed vocabulary a route set selects beyond its per-route specs: the
//! two-tier token gate, the response contract, the mount conditions and the
//! named body limits.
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
//! set at all. A named body limit is resolved when the set
//! is mounted, from the set's own state, and the declaration carries its name
//! rather than a number.
//!
//! The labels are the cells the route-table projection prints.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::authz::{AuthzPolicy, HandlerVerifier};
use crate::protection::ContextKind;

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
    pub const fn policy(self) -> AuthzPolicy {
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

/// A condition the API mount evaluates before it mounts a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteCondition {
    DocumentsEnabled,
    McpProxyBackends,
    Feature(BuildFeature),
}

impl RouteCondition {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DocumentsEnabled => "files.documents.enabled",
            Self::McpProxyBackends => "mcp-proxy-backends",
            Self::Feature(BuildFeature::Bridge) => "feature:bridge",
            Self::Feature(BuildFeature::Otel) => "feature:otel",
        }
    }
}

/// A body ceiling read from configuration when its set is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedBodyLimit {
    DocumentContent,
    UploadPart,
    DriveUpload,
}

impl NamedBodyLimit {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DocumentContent => "DocumentsState::max_body_bytes",
            Self::UploadPart => "uploads.part_size_bytes+PART_BODY_SLACK(64KiB)",
            Self::DriveUpload => "documents::body_limit(max_upload_bytes+64KiB)",
        }
    }
}
