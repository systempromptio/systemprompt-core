//! A provider refusing the instance's own upstream credential is never relayed
//! as the gateway's own 401 or 403: a client reads those as the instance
//! refusing its session token and signs the user out. The refusal becomes a
//! 502 typed `upstream_credential_refused` that names the provider and model
//! and carries nothing of the provider's body, while the gateway's own refusal
//! of the caller's credential keeps its 401 and gains a stable key.

use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::Value;
use systemprompt_gateway::protocol::outbound::UpstreamError;
use systemprompt_gateway::service::upstream_refusal::{
    UPSTREAM_CREDENTIAL_REFUSED, UpstreamCredentialRefused, credential_refusal_status,
};
use systemprompt_gateway::service::{DispatchError, GatewayError, upstream_status};
use systemprompt_gateway_entry::http::messages::dispatch::errors::map_dispatch_error;
use systemprompt_gateway_entry::http::messages::error::{
    AUTHENTICATION_REFUSED_KEY, RejectionError,
};

const PROVIDER_BODY: &str = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key sk-ant-secret"}}"#;

fn status(code: u16) -> UpstreamError {
    UpstreamError::Status {
        provider: "anthropic/api".to_owned(),
        status: code,
        message: "invalid x-api-key".to_owned(),
        body: Box::new(bytes::Bytes::from_static(PROVIDER_BODY.as_bytes())),
        retry_after: None,
        request_id: None,
    }
}

fn relayed(code: u16) -> UpstreamError {
    UpstreamError::Relayed {
        provider: "anthropic/api".to_owned(),
        status: code,
        headers: Box::new(http::HeaderMap::new()),
        body: Box::new(bytes::Bytes::from_static(PROVIDER_BODY.as_bytes())),
    }
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("read the response body");
    let text = String::from_utf8(bytes.to_vec()).expect("utf-8 body");
    assert!(
        !text.contains("sk-ant-secret"),
        "provider body leaked: {text}"
    );
    assert!(
        !text.contains("invalid x-api-key"),
        "provider message leaked: {text}"
    );
    serde_json::from_str(&text).expect("a JSON error body")
}

#[test]
fn only_an_upstream_401_or_403_is_a_credential_refusal() {
    for code in [401u16, 403] {
        assert_eq!(credential_refusal_status(&status(code)), Some(code));
        assert_eq!(credential_refusal_status(&relayed(code)), Some(code));
    }
    for code in [400u16, 404, 429, 500, 502, 503] {
        assert_eq!(credential_refusal_status(&status(code)), None, "{code}");
    }
}

#[test]
fn an_upstream_credential_refusal_never_maps_to_the_gateways_own_auth_status() {
    for code in [401u16, 403] {
        assert_eq!(upstream_status(&status(code)), StatusCode::BAD_GATEWAY);
        assert_eq!(upstream_status(&relayed(code)), StatusCode::BAD_GATEWAY);
    }
    assert_eq!(upstream_status(&status(429)), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        upstream_status(&relayed(429)),
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(upstream_status(&status(500)), StatusCode::BAD_GATEWAY);
    assert_eq!(upstream_status(&status(503)), StatusCode::BAD_GATEWAY);
    assert_eq!(upstream_status(&status(504)), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(upstream_status(&relayed(400)), StatusCode::BAD_REQUEST);
}

#[test]
fn at_provider_types_the_refusal_and_keeps_the_upstream_cause() {
    let typed = GatewayError::from(status(401)).at_provider("anthropic", "claude-sonnet-5-5");
    let GatewayError::UpstreamCredentialRefused(UpstreamCredentialRefused {
        ref provider,
        ref model,
        upstream_status,
        ..
    }) = typed
    else {
        panic!("an upstream 401 must be typed as a credential refusal: {typed:?}");
    };
    assert_eq!(provider, "anthropic");
    assert_eq!(model, "claude-sonnet-5-5");
    assert_eq!(upstream_status, 401);
    assert_eq!(typed.status(), StatusCode::BAD_GATEWAY);
    assert!(
        typed.upstream().is_some(),
        "failover still sees the upstream answer"
    );

    let untouched = GatewayError::from(status(429)).at_provider("anthropic", "m");
    assert!(matches!(untouched, GatewayError::Upstream(_)));
}

#[tokio::test]
async fn an_upstream_401_becomes_a_typed_502_naming_provider_and_model() {
    let error = GatewayError::from(status(401)).at_provider("anthropic", "claude-sonnet-5-5");
    let response = map_dispatch_error(DispatchError::Recorded(error))
        .expect("a credential refusal renders its own typed body");
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = json_body(response).await;
    assert_eq!(body["error"]["type"], UPSTREAM_CREDENTIAL_REFUSED);
    assert_eq!(body["error"]["error_key"], "upstream_credential_refused");
    assert_eq!(body["error"]["provider"], "anthropic");
    assert_eq!(body["error"]["model"], "claude-sonnet-5-5");
    assert_eq!(body["error"]["upstream_status"], 401);
}

#[tokio::test]
async fn an_untyped_upstream_403_is_still_never_relayed_as_403() {
    for error in [status(403), relayed(403), relayed(401)] {
        let response = map_dispatch_error(DispatchError::Recorded(GatewayError::from(error)))
            .expect("a credential refusal renders its own typed body");
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        let body = json_body(response).await;
        assert_eq!(body["error"]["type"], UPSTREAM_CREDENTIAL_REFUSED);
        assert_eq!(body["error"]["provider"], "anthropic/api");
        assert_eq!(body["error"]["model"], Value::Null);
    }
}

#[tokio::test]
async fn the_gateways_own_auth_refusal_keeps_401_and_carries_its_key() {
    let rejection = RejectionError::unauthenticated("Invalid or revoked API key");
    assert_eq!(rejection.status, StatusCode::UNAUTHORIZED);
    assert_eq!(rejection.error_key, Some(AUTHENTICATION_REFUSED_KEY));
    let response = rejection.into_response();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["type"], "authentication_error");
    assert_eq!(body["error"]["error_key"], "gateway_authentication_refused");
}
