//! The composition: version check, lifecycle and admitted features.

use std::sync::Arc;

use systemprompt_mobile::{
    App, AppFacts, AppRelease, AppState, InstanceDiscovery, MobileError, MobilePlatform,
    VersionCheck, compiled_features,
};

const APP_ID: &str = "io.systemprompt.mobile";

fn app(version: &str, platform: MobilePlatform) -> Result<Arc<App>, MobileError> {
    App::new(AppFacts {
        app_id: APP_ID.to_owned(),
        app_version: version.to_owned(),
        platform,
        os_version: "14".to_owned(),
        product_features: Vec::new(),
        host: systemprompt_identifiers::HostId::new("fixture-host"),
        cleartext: systemprompt_mobile::CleartextPolicy {
            build: systemprompt_mobile::AppBuild::Debug,
            debug_hosts: Vec::new(),
        },
    })
}

fn release(app_id: &str, min_version: Option<&str>) -> AppRelease {
    AppRelease {
        app_id: app_id.to_owned(),
        min_version: min_version.map(str::to_owned),
        location: "https://demo.systemprompt.io/v1/bridge/download/android".to_owned(),
    }
}

fn discovery(android: Option<AppRelease>) -> InstanceDiscovery {
    InstanceDiscovery {
        address: "https://demo.systemprompt.io".to_owned(),
        display_name: None,
        sign_in_hint: None,
        ios: None,
        android,
    }
}

#[test]
fn an_app_version_that_is_not_semantic_is_refused() {
    assert_eq!(
        app("seventy", MobilePlatform::Android).map(|_| ()),
        Err(MobileError::InvalidAppVersion)
    );
}

#[test]
fn a_version_below_the_minimum_names_the_update_address() {
    let app = app("0.69.9", MobilePlatform::Android).expect("an app");
    assert_eq!(
        app.check_version(discovery(Some(release(APP_ID, Some("0.70.0"))))),
        VersionCheck::BelowMinimum {
            minimum: "0.70.0".to_owned(),
            update_address: "https://demo.systemprompt.io/v1/bridge/download/android".to_owned(),
        }
    );
}

#[test]
fn a_version_at_or_above_the_minimum_or_with_none_is_supported() {
    let app = app("0.70.0", MobilePlatform::Android).expect("an app");
    assert_eq!(
        app.check_version(discovery(Some(release(APP_ID, Some("0.70.0"))))),
        VersionCheck::Supported
    );
    assert_eq!(
        app.check_version(discovery(Some(release(APP_ID, None)))),
        VersionCheck::Supported
    );
}

#[test]
fn an_instance_offering_no_app_for_this_platform_or_id_is_not_offered() {
    let android = app("0.70.0", MobilePlatform::Android).expect("an app");
    assert_eq!(
        android.check_version(discovery(None)),
        VersionCheck::NotOffered
    );
    assert_eq!(
        android.check_version(discovery(Some(release("io.example.other", Some("9.0.0"))))),
        VersionCheck::NotOffered
    );
    let ios = app("0.70.0", MobilePlatform::Ios).expect("an app");
    assert_eq!(
        ios.check_version(discovery(Some(release(APP_ID, Some("9.0.0"))))),
        VersionCheck::NotOffered
    );
}

#[test]
fn the_lifecycle_starts_in_the_background_and_stops_for_good_at_shutdown() {
    let app = app("0.70.0", MobilePlatform::Android).expect("an app");
    let mut watched = app.lifecycle().subscribe();
    assert_eq!(app.lifecycle().current(), AppState::Background);

    app.foreground();
    assert!(watched.has_changed().expect("a sender"));
    assert_eq!(*watched.borrow_and_update(), AppState::Foreground);

    app.foreground();
    assert!(!watched.has_changed().expect("a sender"));

    app.shutdown();
    app.foreground();
    assert_eq!(app.lifecycle().current(), AppState::ShutDown);
}

#[test]
fn no_session_is_handed_out_before_sign_in() {
    let app = app("0.70.0", MobilePlatform::Android).expect("an app");
    assert_eq!(app.session().map(|_| ()), Err(MobileError::NotSignedIn));
}

#[test]
fn the_compiled_slices_are_a_subsequence_of_the_fixed_order() {
    use systemprompt_identifiers::PhoneFeatureId;
    let order = [
        "chat",
        "runs",
        "approvals",
        "inbox",
        "documents",
        "preferences",
    ]
    .map(PhoneFeatureId::new);
    let compiled = compiled_features();
    let mut rest = order.iter();
    for feature in &compiled {
        assert!(
            rest.any(|next| next == feature),
            "{feature:?} is listed twice or out of order in {compiled:?}"
        );
    }
}
