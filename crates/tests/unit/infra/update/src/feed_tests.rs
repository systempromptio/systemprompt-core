use std::path::PathBuf;

use systemprompt_update::{
    Anonymous, BearerAuth, Channel, InstallStrategy, Product, UpdateError, UpdateStatus,
    UpdateTarget, check,
};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn target(server: &MockServer) -> UpdateTarget {
    UpdateTarget {
        product: Product::Harness,
        version: "1.0.0".to_owned(),
        platform: "macos".to_owned(),
        base_url: server.uri(),
        channel: Some(Channel::try_new("beta").expect("channel")),
        data_dir: PathBuf::from("unused"),
        binary_name: "systemprompt-harness".to_owned(),
        install: InstallStrategy::AppBundle,
    }
}

#[tokio::test]
async fn a_check_asks_the_harness_feed_with_the_session_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/harness/latest"))
        .and(query_param("platform", "macos"))
        .and(query_param("channel", "beta"))
        .and(header("authorization", "Bearer session-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "version": "1.1.0",
            "sha256": "0".repeat(64),
            "size": 3,
            "notes": "- Faster sync",
        })))
        .expect(1)
        .mount(&server)
        .await;

    let (status, manifest) = check(
        &reqwest::Client::new(),
        &target(&server),
        &BearerAuth::new("session-token"),
        None,
        false,
    )
    .await
    .expect("check");

    assert!(status.is_available());
    assert_eq!(
        status,
        UpdateStatus::Available {
            version: "1.1.0".to_owned(),
            notes_url: None,
        }
    );
    assert_eq!(manifest.notes.as_deref(), Some("- Faster sync"));
}

#[tokio::test]
async fn a_feed_that_refuses_reports_its_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/harness/latest"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let err = check(
        &reqwest::Client::new(),
        &target(&server),
        &BearerAuth::new("expired"),
        None,
        true,
    )
    .await
    .expect_err("refused");
    assert!(
        matches!(err, UpdateError::FeedStatus { status } if status == reqwest::StatusCode::UNAUTHORIZED),
        "{err:?}"
    );
}

#[tokio::test]
async fn an_app_below_its_floor_asks_the_feed_with_no_credential() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/harness/latest"))
        .and(query_param("platform", "macos"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "version": "1.1.0",
            "sha256": "0".repeat(64),
            "size": 3,
        })))
        .expect(1)
        .mount(&server)
        .await;

    let mut desktop = target(&server);
    desktop.channel = None;
    let (status, _) = check(&reqwest::Client::new(), &desktop, &Anonymous, None, false)
        .await
        .expect("check");
    assert!(status.is_available());
    let requests = server.received_requests().await.expect("recorded");
    assert!(
        requests
            .iter()
            .all(|request| !request.headers.contains_key("authorization"))
    );
}
