//! The harness half of first run, as the device client reads it: a manifest
//! refused with a `403` keeps its `error_key` typed, the discovery
//! document's `harness` offer reaches `InstanceDiscovery`, and a client
//! that makes no host claim sends no client header.

use serde_json::json;
use systemprompt_device::client::{ClientError, ManifestKey};
use systemprompt_device::view::{SignInFailure, SyncErrorKind};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::HarnessOffer;
use systemprompt_models::bridge::session::{HARNESS_HOST_WITHHELD, HARNESS_NOT_ENABLED_FOR_USER};

use crate::client::support::{FakeInstance, FakeResponse, jwt};

fn any_key() -> ManifestKey {
    ManifestKey::from_raw([7; 32])
}

async fn refused_with(key: &'static str) -> ClientError {
    let fake = FakeInstance::start(move |_| {
        FakeResponse::json(
            403,
            &json!({ "code": "403", "message": "refused", "error_key": key }),
        )
    })
    .await;
    fake.client()
        .manifest(&jwt(), &any_key(), None, true)
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_refused_manifest_keeps_its_error_key() {
    for key in [HARNESS_HOST_WITHHELD, HARNESS_NOT_ENABLED_FOR_USER] {
        let error = refused_with(key).await;
        let ClientError::Forbidden { error_key, .. } = &error else {
            panic!("expected a forbidden refusal, got {error:?}");
        };
        assert_eq!(error_key.as_deref(), Some(key));
        assert_eq!(error.status(), Some(403));
        assert!(
            !error.refuses_token(),
            "a forbidden manifest is not a dead credential"
        );
    }
}

#[tokio::test]
async fn a_harness_refusal_names_itself_at_sign_in_and_sync() {
    let withheld = refused_with(HARNESS_HOST_WITHHELD).await;
    assert_eq!(
        withheld.sign_in_failure(),
        SignInFailure::HarnessHostWithheld
    );
    assert_eq!(
        withheld.sync_error_kind(),
        SyncErrorKind::HarnessHostWithheld
    );
    let not_enabled = refused_with(HARNESS_NOT_ENABLED_FOR_USER).await;
    assert_eq!(
        not_enabled.sign_in_failure(),
        SignInFailure::HarnessNotEnabledForUser
    );
    assert_eq!(
        not_enabled.sync_error_kind(),
        SyncErrorKind::HarnessNotEnabledForUser
    );
    let other = refused_with("policy_denied").await;
    assert_eq!(other.sign_in_failure(), SignInFailure::Refused);
    assert_eq!(other.sync_error_kind(), SyncErrorKind::Invalid);
}

#[tokio::test]
async fn discovery_carries_the_harness_offer() {
    let fake = FakeInstance::start(|request| match request.path() {
        ApiPaths::WELLKNOWN_BRIDGE => FakeResponse::json(
            200,
            &json!({
                "contract": "1",
                "device_link_path": "/bridge-auth/device-link",
                "identity_path": "/api/public/bridge/whoami",
                "enabled_hosts": [],
                "harness": { "state": "served", "admitted_extensions": ["drive"] }
            }),
        ),
        _ => FakeResponse::status(404),
    })
    .await;
    let discovery = fake.client().discover().await.unwrap();
    assert_eq!(
        discovery.harness,
        Some(HarnessOffer::Served {
            admitted_extensions: vec![HostExtensionId::try_new("drive").unwrap()],
        })
    );

    let older = FakeInstance::start(|_| FakeResponse::status(404)).await;
    assert_eq!(older.client().discover().await.unwrap().harness, None);
}

#[tokio::test]
async fn a_client_without_a_host_claim_sends_no_client_header() {
    let fake = FakeInstance::start(|_| FakeResponse::status(404)).await;
    fake.client().discover().await.unwrap();
    assert_eq!(fake.last().header("x-systemprompt-client"), Some("harness"));

    fake.client().without_host_claim().discover().await.unwrap();
    assert_eq!(fake.last().header("x-systemprompt-client"), None);
}
