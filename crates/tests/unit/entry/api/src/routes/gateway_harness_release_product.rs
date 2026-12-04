//! Which spec each product's feed resolves: the bridge reads
//! `bridge_releases` and refuses any channel, the harness reads
//! `harness_releases` and its declared channels, and only the bridge's
//! Android app is ever served to a caller with no credential.

use axum::http::StatusCode;
use axum::response::IntoResponse;
use systemprompt_gateway_entry::http::bridge::release::{ReleaseError, ReleaseProduct};
use systemprompt_manifest::services::gateway::GatewayState;
use systemprompt_manifest::services::{GatewayConfigSpec, ServicesConfig};

fn services(gateway: serde_json::Value) -> ServicesConfig {
    let spec: GatewayConfigSpec = serde_json::from_value(gateway).expect("gateway spec parses");
    ServicesConfig {
        gateway: Some(GatewayState::Resolved(spec.resolve())),
        ..ServicesConfig::default()
    }
}

fn both() -> ServicesConfig {
    services(serde_json::json!({
        "bridge_releases": {
            "repo": "systempromptio/bridge",
            "assets": { "android": "example-android.apk" },
        },
        "harness_releases": {
            "repo": "systempromptio/harness",
            "channels": { "canary": { "tag_prefix": "harness-canary-v" } },
        },
        "bridge_instance": {
            "device_link_path": "/bridge-auth/device-link",
            "identity_path": "/api/public/bridge/whoami",
            "clients": { "android": { "app_id": "io.example.android" } },
        },
    }))
}

#[test]
fn each_product_reads_its_own_section() {
    let config = both();
    let bridge = ReleaseProduct::Bridge
        .spec(&config, None)
        .expect("bridge feed");
    let harness = ReleaseProduct::Harness
        .spec(&config, None)
        .expect("harness feed");
    let canary = ReleaseProduct::Harness
        .spec(&config, Some("canary"))
        .expect("canary feed");

    assert_eq!(bridge.repo, "systempromptio/bridge");
    assert_eq!(bridge.tag_prefix, "bridge-v");
    assert_eq!(harness.repo, "systempromptio/harness");
    assert_eq!(harness.tag_prefix, "harness-v");
    assert_eq!(canary.tag_prefix, "harness-canary-v");
}

#[test]
fn a_channel_on_the_bridge_feed_or_an_undeclared_harness_channel_is_a_not_found() {
    let config = both();
    for (product, channel) in [
        (ReleaseProduct::Bridge, "canary"),
        (ReleaseProduct::Harness, "beta"),
    ] {
        let error = product
            .spec(&config, Some(channel))
            .expect_err(&format!("{product:?}"));
        assert!(
            matches!(error, ReleaseError::UnknownChannel { channel: ref c } if c == channel),
            "{error:?}"
        );
        assert_eq!(error.status(), StatusCode::NOT_FOUND);
        assert_eq!(error.error_key(), "release_channel_not_published");
    }
}

#[test]
fn a_gateway_without_a_harness_section_answers_harness_not_configured() {
    let config = services(serde_json::json!({
        "bridge_releases": { "repo": "systempromptio/bridge" },
    }));
    let error = ReleaseProduct::Harness
        .spec(&config, None)
        .expect_err("no harness section");
    assert!(
        matches!(error, ReleaseError::HarnessNotConfigured),
        "{error:?}"
    );
    assert_eq!(error.error_key(), "harness_releases_not_configured");
    assert_eq!(error.into_response().status(), StatusCode::NOT_FOUND);
    assert!(ReleaseProduct::Bridge.spec(&config, None).is_ok());
}

#[test]
fn only_the_bridge_feed_serves_the_offered_app_anonymously() {
    let config = both();
    assert!(ReleaseProduct::Bridge.serves_anonymously(&config, "android"));
    assert!(!ReleaseProduct::Bridge.serves_anonymously(&config, "linux-x86_64"));
    assert!(!ReleaseProduct::Harness.serves_anonymously(&config, "android"));
    assert!(!ReleaseProduct::Harness.serves_anonymously(&config, "linux-x86_64"));
}
