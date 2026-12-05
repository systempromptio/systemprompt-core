//! A route's step-up runs on that route alone, and a set waiting on a provided
//! value is mounted only while the conferral row the table binds it to carries
//! a value; both through a real mount.

use axum::Router;
use axum::http::StatusCode;
use systemprompt_api::services::middleware::{MountError, mount_admitted};
use systemprompt_api::services::server::routes::Composed;
use systemprompt_extension::Admitted;
use systemprompt_extension::admitted::AdmittedParts;
use systemprompt_extension::reserved::{
    ConditionRow, ConferralName, ReservationParts, Reservations, SealedConferral,
};
use systemprompt_extension::router::{ProvidedValue, RouteCondition, StepUp, StepUpWindow};
use systemprompt_identifiers::ExtensionId;
use systemprompt_provider_contracts::{Conferred, Dependencies};

use super::super::admitted_mount::{kernel_with, layers};
use super::super::forge::{PLAIN_LIMITS, ok, routed};
use super::{OWNER, PATHS, SHAPES, documents, get, mount, send, spec};

const LIVE_PAGES: &str = "live-pages";

const CONFERRALS: &[SealedConferral] = &[SealedConferral::new(
    ConferralName::new(LIVE_PAGES),
    "documents",
    OWNER,
)];

const CONDITION_ROWS: &[ConditionRow] = &[ConditionRow::new(
    ProvidedValue::LivePages,
    ConferralName::new(LIVE_PAGES),
)];

#[derive(Debug)]
struct LiveProbe;

#[tokio::test]
async fn a_selected_step_up_runs_on_its_route_alone() {
    let set = documents()
        .route(http::Method::DELETE, "/{id}", ok, spec(PLAIN_LIMITS))
        .step_up(StepUp::RecentSignIn(StepUpWindow::UiSession))
        .route(http::Method::GET, "/{id}/plain", ok, spec(PLAIN_LIMITS))
        .build();
    let router = mount(set).await.expect("the stepped-up set mounts");
    let delete = axum::extract::Request::delete("/api/v1/documents/doc-1")
        .body(axum::body::Body::empty())
        .expect("valid request");
    assert_eq!(
        send(router.clone(), delete).await.status(),
        StatusCode::UNAUTHORIZED,
        "the step-up refuses a request that carries no recent sign-in"
    );
    assert_eq!(
        send(router, get("/api/v1/documents/doc-1/plain"))
            .await
            .status(),
        StatusCode::OK,
        "negative control: the route beside it selects no step-up"
    );
}

async fn mount_waiting(state: Dependencies) -> Result<Router, MountError> {
    let set = documents()
        .when(RouteCondition::Provided(ProvidedValue::LivePages))
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    let admitted = Admitted::__from_facade(AdmittedParts {
        reservations: Reservations::__from_facade(ReservationParts {
            paths: PATHS,
            shapes: SHAPES,
            conferrals: CONFERRALS,
            core_ids: &["documents", OWNER],
            condition_rows: CONDITION_ROWS,
            ..ReservationParts::default()
        }),
        routes: vec![routed(OWNER, set, Vec::new())],
        ..AdmittedParts::default()
    });
    mount_admitted(
        Router::new(),
        Composed {
            admitted: &admitted,
            kernel: &kernel_with(state),
        },
        &layers().await,
        &|_| true,
        &|_, router| router,
    )
}

#[tokio::test]
async fn a_set_waiting_on_a_provided_value_is_mounted_only_while_it_is_provided() {
    let provided = Dependencies::default().with_sealed_conferred(
        LiveProbe,
        Conferred {
            holder: ExtensionId::new(OWNER),
            row: LIVE_PAGES,
        },
    );
    let mounted = mount_waiting(provided)
        .await
        .expect("the waiting set mounts");
    assert_eq!(
        send(mounted, get("/api/v1/documents/doc-1")).await.status(),
        StatusCode::OK,
        "the row carries a value, so the routes exist"
    );
    let absent = mount_waiting(Dependencies::default())
        .await
        .expect("an unmet condition withholds the set without failing the mount");
    assert_eq!(
        send(absent, get("/api/v1/documents/doc-1")).await.status(),
        StatusCode::NOT_FOUND,
        "the row carries no value, so the routes are absent"
    );
}
