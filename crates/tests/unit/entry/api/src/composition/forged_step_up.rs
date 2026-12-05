//! The kernel's re-check of a per-route step-up and a provided-value
//! condition: an install's step-up or provided-value condition, a core
//! member's step-up at a base another member holds, a set waiting on a value
//! whose conferral row another member holds, and a core gateway route
//! selecting a step-up or waiting on a provided value are refused; a core
//! member other than `marketplace-http` waiting on the consumer catalogue,
//! and an install selecting the consumer origin layer, are refused alike. A
//! route's
//! plan carries its step-up, and two plans that differ only in it still share
//! one protection, so one rate bucket.

use systemprompt_api::services::middleware::{MountError, recheck, route_plan};
use systemprompt_extension::admitted::{AdmittedGatewayRoute, AdmittedRouteSet};
use systemprompt_extension::router::{
    Allowance, BaseRef, GatewayPath, GatewayRouteDecl, ProvidedValue, RouteCondition, RouteSet,
    RouteSetBuilder, RouteSpec, StepUp, StepUpWindow, unheld_condition,
};
use systemprompt_extension::{ProtectionLayer, RouteGroup, StandingTag};
use systemprompt_identifiers::ExtensionId;

use super::forge::{ANALYTICS, ProbeState, entry, forged, ok, routed, spec_of};

const RECENT_SIGN_IN: StepUp = StepUp::RecentSignIn(StepUpWindow::UiSession);

fn analytics_spec() -> RouteSpec {
    spec_of(entry(
        "analytics-http",
        BaseRef::Path(ANALYTICS),
        Allowance::ReservedPrefix,
    ))
}

fn stepped_up_analytics() -> RouteSet {
    RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .step_up(RECENT_SIGN_IN)
        .build()
}

#[test]
fn an_install_step_up_is_refused_by_the_kernel() {
    let install = AdmittedRouteSet {
        owner: ExtensionId::new("probe-install"),
        standing: StandingTag::Install,
        set: stepped_up_analytics(),
        handles: Vec::new(),
    };
    let outcome = recheck(&forged(vec![install], vec![]));
    assert!(
        matches!(&outcome, Err(MountError::SelectionByInstall { .. })),
        "{outcome:?}"
    );
}

#[test]
fn an_install_set_waiting_on_a_provided_value_is_refused_by_the_kernel() {
    let install = AdmittedRouteSet {
        owner: ExtensionId::new("probe-install"),
        standing: StandingTag::Install,
        set: RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
            .when(RouteCondition::Provided(ProvidedValue::LivePages))
            .route(http::Method::GET, "/stream", ok, analytics_spec())
            .build(),
        handles: Vec::new(),
    };
    let outcome = recheck(&forged(vec![install], vec![]));
    assert!(
        matches!(&outcome, Err(MountError::SelectionByInstall { .. })),
        "{outcome:?}"
    );
}

fn notifications_gateway(
    select: fn(RouteSetBuilder<ProbeState>) -> RouteSet,
) -> AdmittedGatewayRoute {
    let shape = entry(
        "notifications-http",
        BaseRef::Gateway(GatewayPath::BridgeNotifications),
        Allowance::GatewayRoute,
    );
    let spec = RouteSpec::new(shape.shape.policy, shape.shape.context, shape.shape.limits);
    let builder = RouteSet::gateway::<ProbeState>(GatewayPath::BridgeNotifications, shape.group)
        .route(http::Method::POST, "/bridge/notifications/read", ok, spec);
    AdmittedGatewayRoute {
        owner: ExtensionId::new("notifications-http"),
        decl: GatewayRouteDecl::new(select(builder)),
    }
}

#[test]
fn a_core_gateway_route_selecting_a_step_up_or_a_provided_value_is_refused() {
    for (what, route) in [
        (
            "step-up",
            notifications_gateway(|builder| builder.step_up(RECENT_SIGN_IN).build()),
        ),
        (
            "provided value",
            notifications_gateway(|builder| {
                builder
                    .when(RouteCondition::Provided(ProvidedValue::LivePages))
                    .build()
            }),
        ),
    ] {
        let outcome = recheck(&forged(vec![], vec![route]));
        assert!(
            matches!(
                &outcome,
                Err(MountError::GatewayRouteSelection { owner })
                    if owner.as_str() == "notifications-http"
            ),
            "{what}: {outcome:?}"
        );
    }
    recheck(&forged(
        vec![],
        vec![notifications_gateway(RouteSetBuilder::<ProbeState>::build)],
    ))
    .expect("negative control: the same gateway route without a selection passes");
}

#[test]
fn a_step_up_at_a_base_another_member_holds_is_refused() {
    let outcome = recheck(&forged(
        vec![routed("content-http", stepped_up_analytics(), vec![])],
        vec![],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::SelectionOnUnownedBase { base, owner })
                if *base == ANALYTICS && owner.as_str() == "content-http"
        ),
        "{outcome:?}"
    );
    assert!(
        recheck(&forged(
            vec![routed("analytics-http", stepped_up_analytics(), vec![])],
            vec![],
        ))
        .is_ok(),
        "negative control: the member that holds the base selects a step-up there"
    );
}

#[test]
fn a_set_waiting_on_a_value_whose_row_another_member_holds_is_refused() {
    let set = RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .when(RouteCondition::Provided(ProvidedValue::LivePages))
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build();
    let outcome = recheck(&forged(vec![routed("analytics-http", set, vec![])], vec![]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::ConditionRowUnheld { owner, value: ProvidedValue::LivePages, .. })
                if owner.as_str() == "analytics-http"
        ),
        "{outcome:?}"
    );
    let conditions = [RouteCondition::Provided(ProvidedValue::LivePages)];
    assert_eq!(
        unheld_condition(
            systemprompt_test_fixtures::reservations(),
            &conditions,
            "files-http"
        ),
        None,
        "negative control: the live-pages row's holder holds the condition"
    );
}

#[test]
fn a_plan_carries_its_step_up_and_shares_protection_with_its_plain_neighbour() {
    let set = RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .step_up(RECENT_SIGN_IN)
        .route(http::Method::GET, "/plain", ok, analytics_spec())
        .build();
    let [stepped, plain] = set.defs() else {
        panic!("the set declares two routes");
    };
    let stepped = route_plan(&set, stepped);
    let plain = route_plan(&set, plain);
    assert_eq!(stepped.step_up, Some(RECENT_SIGN_IN));
    assert_eq!(plain.step_up, None);
    assert_ne!(stepped, plain, "plan equality includes the step-up");
    assert!(
        stepped.shares_protection(&plain),
        "the step-up sits on its route alone, so both routes share one protection"
    );
}

#[test]
fn a_core_member_waiting_on_the_consumer_catalogue_is_refused_by_the_kernel() {
    let set = RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .when(RouteCondition::Provided(ProvidedValue::ConsumerCatalog))
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build();
    let outcome = recheck(&forged(vec![routed("analytics-http", set, vec![])], vec![]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::ConditionRowUnheld { owner, value: ProvidedValue::ConsumerCatalog, .. })
                if owner.as_str() == "analytics-http"
        ),
        "{outcome:?}"
    );
}

#[test]
fn an_install_selecting_the_consumer_origin_layer_is_refused_by_the_kernel() {
    let install = AdmittedRouteSet {
        owner: ExtensionId::new("probe-install"),
        standing: StandingTag::Install,
        set: RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
            .layer(ProtectionLayer::ConsumerOrigin)
            .route(http::Method::GET, "/stream", ok, analytics_spec())
            .build(),
        handles: Vec::new(),
    };
    let outcome = recheck(&forged(vec![install], vec![]));
    assert!(
        matches!(&outcome, Err(MountError::SelectionByInstall { .. })),
        "{outcome:?}"
    );
}
