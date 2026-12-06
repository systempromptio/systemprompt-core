//! Probe extensions and fixtures shared by the composition acceptance tests.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use systemprompt::composition::reservations;
use systemprompt::{Composition, CompositionError, reference};
use systemprompt_extension::reserved::PrivilegedShape;
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    Admitted, AuthzPolicy, ContextKind, ContributionError, Contributions, Extension,
    ExtensionMetadata, FromState, MissingDependency, RateBudget, RateLimit, Resolved, RouteGroup,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::{DisabledExtension, Profile};
use systemprompt_provider_contracts::Dependencies;
use systemprompt_runtime::Kernel;
use systemprompt_traits::{BackgroundTasks, DatabaseHandle};

type ContributeFn = Arc<dyn Fn(&mut Contributions<'_>) + Send + Sync>;

pub(crate) struct Probe {
    id: &'static str,
    contribute: ContributeFn,
}

impl Probe {
    pub(crate) fn new(
        id: &'static str,
        f: impl Fn(&mut Contributions<'_>) + Send + Sync + 'static,
    ) -> Self {
        Self {
            id,
            contribute: Arc::new(f),
        }
    }
}

impl Extension for Probe {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: self.id,
            name: self.id,
            version: "0.0.0",
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        (self.contribute)(c);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ProbeState;

impl FromState for ProbeState {
    fn from_state(_r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self)
    }
}

pub(crate) async fn ok() -> &'static str {
    "ok"
}

pub(crate) const PLAIN_LIMITS: RouteLimits = RouteLimits {
    rate: RateLimit::new("probe", RateBudget::Contexts),
    body: BodyLimit::Default,
};

pub(crate) const PLAIN: RouteSpec =
    RouteSpec::new(AuthzPolicy::user(), ContextKind::User, PLAIN_LIMITS);

pub(crate) const EXT_BASE: BasePath = BasePath::Api(ApiBase::Extension("/api/probe"));

pub(crate) fn shape(
    owner: &'static str,
    base: BaseRef,
    allowance: Allowance,
) -> &'static PrivilegedShape {
    reservations()
        .shapes()
        .find(|entry| entry.owner == owner && entry.base == base && entry.allowance == allowance)
        .expect("the privileged shape is listed")
}

pub(crate) fn reservation_owners() -> BTreeSet<&'static str> {
    let table = reservations();
    table
        .paths()
        .map(|path| path.owner)
        .chain(table.shapes().map(|shape| shape.owner))
        .chain(table.cli().map(|cli| cli.owner))
        .chain(table.conferrals().map(|row| row.holder))
        .collect()
}

/// The hand-mounted paths whose reservation moved from the kernel to the member
/// that serves them, longest prefix first when two match.
pub(crate) const OWNER_MOVES: &[(&str, &str)] = &[
    ("/.well-known/agent-card.json", "agent-http"),
    ("/.well-known/agent-cards", "agent-http"),
    ("/.well-known/apple-app-site-association", "identity-http"),
    ("/.well-known/assetlinks.json", "identity-http"),
    ("/.well-known/jwks.json", "identity-http"),
    ("/.well-known/oauth-authorization-server", "identity-http"),
    ("/.well-known/oauth-protected-resource", "identity-http"),
    ("/.well-known/openid-configuration", "identity-http"),
    ("/.well-known/systemprompt-bridge", "gateway-http"),
    ("/api/public/gateway", "gateway-http"),
    ("/api/v1/admin/api-keys", "identity-http"),
    ("/api/v1/admin/cli", "scheduler"),
    ("/api/v1/admin/services", "scheduler"),
    ("/api/v1/agents", "agent-http"),
    ("/api/v1/consumer", "marketplace-http"),
    ("/api/v1/consumer-devices", "marketplace-http"),
    ("/api/v1/core/oauth", "identity-http"),
    ("/api/v1/core/sso", "identity-http"),
    ("/api/v1/core/users", "identity-http"),
    ("/api/v1/document-folders", "files-http"),
    ("/api/v1/documents", "files-http"),
    ("/api/v1/internal/links", "documents"),
    ("/api/v1/issues", "files-http"),
    ("/api/v1/mcp", "mcp-http"),
    ("/api/v1/mcp/executions", "mcp-http"),
    ("/api/v1/stream", "agent-http"),
    ("/api/v1/sync", "cloud"),
    ("/api/v1/uploads", "files-http"),
    ("/api/v1/webhook", "agent-http"),
    ("/auth/link-passkey", "identity-http"),
    ("/s", "files-http"),
    ("/v1", "gateway-http"),
    ("/v1/auth/bridge", "identity-http"),
    ("/v1/bridge/drive", "files-http"),
];

pub(crate) fn moved_owner(path: &str) -> Option<&'static str> {
    OWNER_MOVES
        .iter()
        .filter(|(prefix, _)| {
            path.strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
        .max_by_key(|(prefix, _)| prefix.len())
        .map(|(_, member)| *member)
}

pub(crate) fn core_owner(owner: &str) -> Option<&'static str> {
    reservation_owners()
        .into_iter()
        .find(|listed| *listed == owner)
}

pub(crate) fn plain_set(base: BasePath, path: &'static str) -> RouteSet {
    RouteSet::at::<ProbeState>(base, RouteGroup::Extensions)
        .route(http::Method::GET, path, ok, PLAIN)
        .build()
}

pub(crate) fn profile(disabled: &[&str]) -> Profile {
    let mut profile = (*systemprompt_test_fixtures::test_boot_profile()).clone();
    profile.extensions.disabled = disabled
        .iter()
        .map(|id| DisabledExtension::literal(ExtensionId::new(*id)))
        .collect();
    profile
}

pub(crate) fn build(composition: Composition) -> Result<Admitted, CompositionError> {
    composition.build(&profile(&[]))
}

pub(crate) fn build_with(probe: Probe) -> Result<Admitted, CompositionError> {
    build(reference().with(probe))
}

#[derive(Debug)]
struct StubDb;

impl DatabaseHandle for StubDb {
    fn is_connected(&self) -> bool {
        true
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

pub(crate) fn kernel() -> Kernel {
    kernel_with(Dependencies::default())
}

pub(crate) fn kernel_with(dependencies: Dependencies) -> Kernel {
    Kernel::new(Arc::new(StubDb), BackgroundTasks::new(), dependencies)
}

#[derive(Debug, Default)]
pub(crate) struct Counter(AtomicUsize);

impl Counter {
    pub(crate) fn hit(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}
