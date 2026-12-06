//! The gateway mount serves the `gateway-http` routes only from that member's
//! admitted gateway declarations: a handoff that admits the holder of the
//! gateway root prefix under install standing carries none of them (an
//! own-prefixes declaration stands only for a core owner), so none of its
//! routes is served.

use crate::routes::served_gateway::served_gateway_with;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use systemprompt_extension::admitted::{AdmittedMember, AdmittedParts};
use systemprompt_extension::contribute::ContributionSink;
use systemprompt_extension::{Admitted, ExtensionMetadata, StandingTag};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::ApiPaths;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_app_context, test_database_url};
use tower::ServiceExt;

fn holder_as_install(ctx: &AppContext) -> Admitted {
    let id = "gateway-http";
    Admitted::__from_facade(AdmittedParts {
        reservations: ctx.admitted().reservations(),
        members: vec![AdmittedMember {
            owner: ExtensionId::new(id),
            metadata: ExtensionMetadata {
                id,
                name: id,
                version: "0.0.1",
            },
            standing: StandingTag::Install,
            sink: ContributionSink::default(),
            secret_grants: Vec::new(),
        }],
        ..AdmittedParts::default()
    })
}

async fn manifest_status(ctx: &AppContext, admitted: &Admitted) -> StatusCode {
    served_gateway_with(ctx, admitted)
        .expect("the gateway mount builds")
        .oneshot(
            Request::get(ApiPaths::gateway_relative(ApiPaths::BRIDGE_MANIFEST))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("the router answers")
        .status()
}

#[tokio::test]
async fn a_gateway_prefix_holder_without_core_standing_mounts_nothing() {
    ensure_test_bootstrap();
    let ctx = test_app_context(&test_database_url()).await;
    assert_ne!(
        manifest_status(&ctx, ctx.admitted()).await,
        StatusCode::NOT_FOUND,
        "control: the core holder serves the manifest route"
    );
    assert_eq!(
        manifest_status(&ctx, &holder_as_install(&ctx)).await,
        StatusCode::NOT_FOUND
    );
}
