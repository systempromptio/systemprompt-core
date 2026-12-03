//! One install member per defect class the contexts refuse, so the proof in
//! the parent module demonstrably detects each class:
//!
//! - A1, a route set under a reserved prefix without its conferral, is refused
//!   at admission with `ReservedPrefix`.
//! - A2, a provide reading a value the kernel inserts only after that provide's
//!   phase, refuses the API context with `KernelError::Provide` naming the
//!   missing type; the same read declared after governance resolves.
//! - A3, a requirement on the token authority, refuses the MCP host (which
//!   serves no HTTP and seeds none) with `KernelError::Missing`.
//! - A4, a route body limit above `server.max_route_body_bytes`, refuses the
//!   API mount with the route-body-limit refusal naming the route.

use std::sync::Arc;

use systemprompt::{CompositionError, reference};
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, MissingDependency, ProvideError, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_governance::policy::PolicyCatalog;
use systemprompt_models::auth::TokenAuthority;
use systemprompt_runtime::KernelError;
use systemprompt_test_fixtures::{Probe, test_boot_profile};

use super::super::reference_boot::{context_over, serve_over};
use super::boot_mcp_host;

#[derive(Clone, Debug)]
struct ProbeState;

impl systemprompt_extension::FromState for ProbeState {
    fn from_state(_r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self)
    }
}

async fn ok() -> &'static str {
    "ok"
}

const PROBE_BASE: BasePath = BasePath::Api(ApiBase::Extension("/api/probe"));

fn spec(body: BodyLimit) -> RouteSpec {
    RouteSpec::new(
        AuthzPolicy::user(),
        ContextKind::User,
        RouteLimits {
            rate: RateLimit::new("probe", RateBudget::Contexts),
            body,
        },
    )
}

fn kernel_error<'a>(error: &'a (dyn std::error::Error + 'static)) -> Option<&'a KernelError> {
    let mut current = Some(error);
    while let Some(error) = current {
        if let Some(found) = error.downcast_ref::<KernelError>() {
            return Some(found);
        }
        current = error.source();
    }
    None
}

#[test]
fn a1_a_route_set_under_a_reserved_prefix_without_its_conferral_is_refused() {
    let error = reference()
        .with(Probe::new("probe-reserved", |c| {
            c.routes(
                RouteSet::at::<ProbeState>(BasePath::Web(WebBase::Root), RouteGroup::Extensions)
                    .route(
                        http::Method::GET,
                        "/api/v1/admin/probe",
                        ok,
                        spec(BodyLimit::Default),
                    )
                    .build(),
            );
        }))
        .build(&test_boot_profile())
        .expect_err("the admin subtree is conferred, never taken");
    assert!(
        matches!(&error, CompositionError::ReservedPrefix { prefix, .. } if *prefix == "/api/v1/admin"),
        "{error:?}"
    );
}

fn reads_policies_early() -> Probe {
    Probe::new("probe-early-read", |c| {
        c.provide(|r: &Resolved<'_>| -> Result<Arc<EarlyRead>, ProvideError> {
            r.get::<Arc<PolicyCatalog>>()?;
            Ok(Arc::new(EarlyRead))
        });
    })
}

fn reads_policies_after_governance() -> Probe {
    Probe::new("probe-early-read", |c| {
        c.provide_after_governance(|r: &Resolved<'_>| -> Result<Arc<EarlyRead>, ProvideError> {
            r.get::<Arc<PolicyCatalog>>()?;
            Ok(Arc::new(EarlyRead))
        });
    })
}

struct EarlyRead;

#[tokio::test]
async fn a2_a_provide_reading_a_value_inserted_after_its_phase_refuses_the_api_context() {
    let admitted = reference()
        .with(reads_policies_early())
        .build(&test_boot_profile())
        .expect("the early read admits; only resolution can see it");
    let error = context_over(admitted)
        .await
        .expect_err("the policy catalog is inserted after the early provides run");
    let found = error
        .chain()
        .find_map(|e| e.downcast_ref::<KernelError>())
        .unwrap_or_else(|| panic!("expected a kernel refusal, got {error:#}"));
    assert!(
        matches!(
            found,
            KernelError::Provide { owner, source: ProvideError::Missing(missing), .. }
                if owner.as_str() == "probe-early-read"
                    && missing.type_name().contains("PolicyCatalog")
        ),
        "{found:?}"
    );

    let admitted = reference()
        .with(reads_policies_after_governance())
        .build(&test_boot_profile())
        .expect("the read after governance admits");
    if let Err(error) = context_over(admitted).await {
        panic!("negative control: the read after governance resolves: {error:#}");
    }
}

#[tokio::test]
async fn a3_a_token_authority_requirement_refuses_the_mcp_host() {
    let Err(error) = boot_mcp_host(|profile| {
        reference()
            .with(Probe::new("probe-token-reader", |c| {
                c.requires::<Arc<dyn TokenAuthority>>();
            }))
            .build(profile)
    })
    .await
    else {
        panic!("the MCP host seeds no token authority");
    };
    let found =
        kernel_error(&error).unwrap_or_else(|| panic!("expected a kernel refusal, got {error:?}"));
    assert!(
        matches!(
            found,
            KernelError::Missing { owner, ty }
                if owner.as_str() == "probe-token-reader" && ty.contains("TokenAuthority")
        ),
        "{found:?}"
    );
}

#[tokio::test]
async fn a4_a_route_body_limit_above_the_profile_ceiling_refuses_the_api_mount() {
    let admitted = reference()
        .with(Probe::new("probe-body", |c| {
            c.routes(
                RouteSet::at::<ProbeState>(PROBE_BASE, RouteGroup::Extensions)
                    .route(
                        http::Method::POST,
                        "/upload",
                        ok,
                        spec(BodyLimit::Bytes(64 * 1024 * 1024)),
                    )
                    .build(),
            );
        }))
        .build(&test_boot_profile())
        .expect("a byte limit is judged at mount, against the profile ceiling");
    let ctx = context_over(admitted)
        .await
        .unwrap_or_else(|error| panic!("the probe resolves: {error:#}"));
    let error = serve_over(&ctx).expect_err("64 MiB is above the fixture ceiling of 16 MiB");
    let message = format!("{error:#}");
    assert!(
        message.contains("/api/probe/upload")
            && message.contains("67108864-byte body limit")
            && message.contains("server.max_route_body_bytes"),
        "{message}"
    );
}
