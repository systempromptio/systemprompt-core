//! Tests for `PhoneClient::list_models`: the route and bearer it sends and
//! the catalog it decodes.

use systemprompt_client::{PhoneClient, PhoneError};
use systemprompt_identifiers::SessionToken;
use systemprompt_models::bridge::catalog::{CatalogModel, ModelCatalog};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn phone(server: &MockServer) -> PhoneClient {
    PhoneClient::new(&server.uri(), SessionToken::new("session-token")).unwrap()
}

#[tokio::test]
async fn list_models_gets_the_catalog_with_the_session_bearer() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("Authorization", "Bearer session-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [
                {
                    "type": "model",
                    "id": "claude-sonnet-test",
                    "display_name": "Claude Sonnet",
                    "created_at": "1970-01-01T00:00:00Z",
                    "max_input_tokens": 200_000,
                    "max_tokens": 64_000
                },
                {
                    "type": "model",
                    "id": "gpt-test",
                    "display_name": "Gpt Test",
                    "created_at": "1970-01-01T00:00:00Z"
                }
            ],
            "has_more": false,
            "first_id": "claude-sonnet-test",
            "last_id": "gpt-test"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let catalog = phone(&server).list_models().await.unwrap();

    assert_eq!(
        catalog,
        ModelCatalog {
            data: vec![
                CatalogModel {
                    id: "claude-sonnet-test".to_owned(),
                    display_name: Some("Claude Sonnet".to_owned()),
                    max_input_tokens: Some(200_000),
                    max_tokens: Some(64_000),
                },
                CatalogModel {
                    id: "gpt-test".to_owned(),
                    display_name: Some("Gpt Test".to_owned()),
                    max_input_tokens: None,
                    max_tokens: None,
                },
            ],
        }
    );
}

#[tokio::test]
async fn list_models_keeps_the_base_path_of_the_instance() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tenant/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "data": [] })))
        .expect(1)
        .mount(&server)
        .await;
    let client = PhoneClient::new(
        &format!("{}/tenant/", server.uri()),
        SessionToken::new("session-token"),
    )
    .unwrap();

    let catalog = client.list_models().await.unwrap();

    assert!(catalog.data.is_empty());
}

#[tokio::test]
async fn a_refused_bearer_is_unauthorised() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let error = phone(&server).list_models().await.unwrap_err();

    assert!(matches!(error, PhoneError::Unauthorised), "{error:?}");
}

#[tokio::test]
async fn a_body_that_is_not_a_catalog_is_undecodable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;

    let error = phone(&server).list_models().await.unwrap_err();

    assert!(matches!(error, PhoneError::Protocol(_)), "{error:?}");
}
