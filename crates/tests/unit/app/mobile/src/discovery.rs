//! `Instances::discover` against a stub instance.

use serde_json::json;
use std::sync::Arc;

use systemprompt_mobile::{App, AppFacts, AppRelease, Instances, MobileError, MobilePlatform};
use systemprompt_models::ApiPaths;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn instances() -> Arc<Instances> {
    App::new(AppFacts {
        app_id: "io.systemprompt.mobile".to_owned(),
        app_version: "0.70.0".to_owned(),
        platform: MobilePlatform::Android,
        os_version: "14".to_owned(),
        product_features: Vec::new(),
        host: systemprompt_identifiers::HostId::new("fixture-host"),
        cleartext: systemprompt_mobile::CleartextPolicy {
            build: systemprompt_mobile::AppBuild::Debug,
            debug_hosts: Vec::new(),
        },
    })
    .expect("an app")
    .instances()
}

async fn instance(response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ApiPaths::WELLKNOWN_BRIDGE))
        .respond_with(response)
        .mount(&server)
        .await;
    server
}

fn document(contract: &str) -> serde_json::Value {
    json!({
        "contract": contract,
        "device_link_path": "/api/v1/bridge/device-link",
        "identity_path": "/api/v1/bridge/identity",
        "branding": { "display_name": "Enterprise Demo", "sign_in_hint": "Use your work account" },
        "enabled_hosts": [],
        "clients": {
            "ios": { "app_id": "io.systemprompt.mobile", "link": "https://testflight.example/join/abc" },
            "android": {
                "app_id": "io.systemprompt.mobile",
                "min_version": "0.70.0",
                "download_path": "/v1/bridge/download/android"
            }
        }
    })
}

#[tokio::test]
async fn discovery_maps_the_document_and_resolves_the_android_download() {
    let server = instance(ResponseTemplate::new(200).set_body_json(document("1"))).await;
    let instances = instances();

    let found = instances.discover(server.uri()).await.expect("a discovery");

    assert_eq!(found.address, server.uri());
    assert_eq!(found.display_name.as_deref(), Some("Enterprise Demo"));
    assert_eq!(found.sign_in_hint.as_deref(), Some("Use your work account"));
    assert_eq!(
        found.ios,
        Some(AppRelease {
            app_id: "io.systemprompt.mobile".to_owned(),
            min_version: None,
            location: "https://testflight.example/join/abc".to_owned(),
        })
    );
    assert_eq!(
        found.android,
        Some(AppRelease {
            app_id: "io.systemprompt.mobile".to_owned(),
            min_version: Some("0.70.0".to_owned()),
            location: format!("{}/v1/bridge/download/android", server.uri()),
        })
    );
    assert_eq!(instances.active(), Some(found));
}

#[tokio::test]
async fn an_instance_with_no_apps_configured_lists_none() {
    let mut body = document("1");
    body.as_object_mut().expect("an object").remove("clients");
    let server = instance(ResponseTemplate::new(200).set_body_json(body)).await;

    let found = instances()
        .discover(server.uri())
        .await
        .expect("a discovery");

    assert_eq!(found.ios, None);
    assert_eq!(found.android, None);
}

#[tokio::test]
async fn an_instance_without_discovery_is_not_found_and_does_not_become_active() {
    let server = instance(ResponseTemplate::new(404)).await;
    let instances = instances();

    assert_eq!(
        instances.discover(server.uri()).await,
        Err(MobileError::NotFound)
    );
    assert_eq!(instances.active(), None);
}

#[tokio::test]
async fn a_server_failure_is_a_refusal_with_its_status() {
    let server = instance(ResponseTemplate::new(503)).await;

    assert_eq!(
        instances().discover(server.uri()).await,
        Err(MobileError::Refused { status: 503 })
    );
}

#[tokio::test]
async fn a_contract_this_build_does_not_read_is_too_old() {
    let server = instance(ResponseTemplate::new(200).set_body_json(document("2"))).await;

    assert_eq!(
        instances().discover(server.uri()).await,
        Err(MobileError::VersionTooOld)
    );
}

#[tokio::test]
async fn an_unreachable_instance_is_a_network_failure() {
    assert_eq!(
        instances().discover("http://127.0.0.1:1".to_owned()).await,
        Err(MobileError::Network)
    );
}

#[tokio::test]
async fn an_address_that_is_not_an_origin_never_reaches_the_network() {
    assert_eq!(
        instances()
            .discover("https://demo.systemprompt.io/admin".to_owned())
            .await,
        Err(MobileError::InvalidAddress)
    );
}

fn release_instances() -> Arc<Instances> {
    App::new(AppFacts {
        app_id: "io.systemprompt.mobile".to_owned(),
        app_version: "0.70.0".to_owned(),
        platform: MobilePlatform::Android,
        os_version: "14".to_owned(),
        product_features: Vec::new(),
        host: systemprompt_identifiers::HostId::new("fixture-host"),
        cleartext: systemprompt_mobile::CleartextPolicy {
            build: systemprompt_mobile::AppBuild::Release,
            debug_hosts: Vec::new(),
        },
    })
    .expect("an app")
    .instances()
}

#[tokio::test]
async fn plain_http_outside_loopback_is_refused_by_a_release_build() {
    for address in ["http://10.0.2.2:8080", "http://demo.systemprompt.io"] {
        assert_eq!(
            release_instances().discover(address.to_owned()).await,
            Err(MobileError::CleartextRefused),
            "{address}"
        );
    }
}

#[tokio::test]
async fn a_release_build_reaches_a_loopback_instance_over_plain_http() {
    let server = instance(ResponseTemplate::new(200).set_body_json(document("1"))).await;

    assert!(release_instances().discover(server.uri()).await.is_ok());
}

#[tokio::test]
async fn every_discovery_failure_is_one_of_the_documented_set() {
    let not_found = instance(ResponseTemplate::new(404)).await;
    let failing = instance(ResponseTemplate::new(503)).await;
    let other = instance(ResponseTemplate::new(200).set_body_json(document("2"))).await;
    let failures = [
        instances().discover("not an address".to_owned()).await,
        release_instances().discover(not_found.uri()).await,
        instances().discover("http://127.0.0.1:1".to_owned()).await,
        instances().discover(not_found.uri()).await,
        instances().discover(failing.uri()).await,
        instances().discover(other.uri()).await,
    ];

    for failure in failures {
        let error = failure.expect_err("each scenario fails");
        assert!(
            matches!(
                error,
                MobileError::InvalidAddress
                    | MobileError::CleartextRefused
                    | MobileError::Network
                    | MobileError::CertificateRefused { .. }
                    | MobileError::NotFound
                    | MobileError::Refused { .. }
                    | MobileError::VersionTooOld
                    | MobileError::Internal { .. }
            ),
            "{error:?} is outside the documented discovery set"
        );
    }
}
