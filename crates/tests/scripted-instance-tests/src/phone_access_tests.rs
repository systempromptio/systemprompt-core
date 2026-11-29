//! What a phone script states about signing in and about the instance:
//! refused pairing codes, a credential refused after its mints, the
//! appearance discovery and the manifest declare, and a delayed manifest.

use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::gateway::{EXCHANGE_CODE_EXPIRED, EXCHANGE_CODE_UNKNOWN};
use systemprompt_scripted_instance::{PairingRefusal, PhoneScript, ScriptedInstance};

use crate::mobile_fixture::Phone;

async fn exchange(instance: &ScriptedInstance, code: &str) -> (StatusCode, Option<String>, Value) {
    let response = Client::new()
        .post(format!(
            "{}{}",
            instance.base_url(),
            ApiPaths::BRIDGE_AUTH_SESSION_PAT
        ))
        .json(&json!({ "code": code }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .map(|value| value.to_str().unwrap().to_owned());
    let body: Value = response.json().await.unwrap();
    (status, retry_after, body)
}

async fn mint(instance: &ScriptedInstance) -> StatusCode {
    Client::new()
        .post(format!(
            "{}{}",
            instance.base_url(),
            ApiPaths::BRIDGE_AUTH_PAT
        ))
        .bearer_auth(instance.pat().as_str())
        .send()
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn each_refused_pairing_code_answers_as_a_real_instance_does() {
    let instance = ScriptedInstance::builder()
        .pairing_code("PAIR-GOOD")
        .refused_pairing_code("PAIR-OLD", PairingRefusal::Expired)
        .refused_pairing_code(
            "PAIR-BUSY",
            PairingRefusal::RateLimited {
                retry_after_secs: Some(30),
            },
        )
        .start()
        .await
        .unwrap();

    let (expired, _, body) = exchange(&instance, "PAIR-OLD").await;
    assert_eq!(expired, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error_key"], EXCHANGE_CODE_EXPIRED);

    let (limited, retry_after, _) = exchange(&instance, "PAIR-BUSY").await;
    assert_eq!(limited, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(retry_after.as_deref(), Some("30"));

    let (unknown, _, body) = exchange(&instance, "PAIR-NEVER").await;
    assert_eq!(unknown, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error_key"], EXCHANGE_CODE_UNKNOWN);

    let (first, _, _) = exchange(&instance, "PAIR-GOOD").await;
    assert_eq!(first, StatusCode::OK);
    let (again, _, body) = exchange(&instance, "PAIR-GOOD").await;
    assert_eq!(again, StatusCode::UNAUTHORIZED);
    assert_eq!(
        body["error_key"], EXCHANGE_CODE_EXPIRED,
        "a spent code reads as expired"
    );
}

#[tokio::test]
async fn a_credential_is_refused_after_its_scripted_mints_and_its_session_with_it() {
    let instance = ScriptedInstance::builder()
        .refuse_credential_after_mints(1)
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let whoami = phone
        .call(reqwest::Method::GET, ApiPaths::BRIDGE_WHOAMI)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(whoami, StatusCode::OK);

    assert_eq!(mint(&instance).await, StatusCode::UNAUTHORIZED);
    let refused = phone
        .call(reqwest::Method::GET, ApiPaths::BRIDGE_WHOAMI)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(refused, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_scripted_appearance_reaches_discovery_and_the_signed_manifest() {
    let script = PhoneScript::from_json(
        r#"{
            "appearance": {
                "branding": { "display_name": "Acme Agents", "sign_in_hint": "Use your Acme account" },
                "theme": "acme",
                "theme_mode": "dark"
            }
        }"#,
    )
    .unwrap();
    let instance = ScriptedInstance::builder()
        .phone_script(script)
        .unwrap()
        .start()
        .await
        .unwrap();

    let discovery: Value = Client::new()
        .get(format!(
            "{}{}",
            instance.base_url(),
            ApiPaths::WELLKNOWN_BRIDGE
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(discovery["branding"]["display_name"], "Acme Agents");
    assert_eq!(
        discovery["branding"]["sign_in_hint"],
        "Use your Acme account"
    );

    let phone = Phone::sign_in(&instance).await;
    let envelope: Value = phone
        .call(reqwest::Method::GET, ApiPaths::BRIDGE_MANIFEST)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let payload: Value = serde_json::from_str(envelope["payload"].as_str().unwrap()).unwrap();
    assert_eq!(payload["branding"]["display_name"], "Acme Agents");
    let harness = payload["marketplaces"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|marketplace| marketplace.get("harness"))
        .unwrap();
    assert_eq!(harness["default_theme"], "acme");
    assert_eq!(harness["theme_mode"], "dark");
}

#[tokio::test]
async fn a_scripted_delay_holds_the_manifest_back() {
    let script = PhoneScript::from_json(r#"{ "manifest_delay_ms": 400 }"#).unwrap();
    let instance = ScriptedInstance::builder()
        .phone_script(script)
        .unwrap()
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let started = Instant::now();
    let status = phone
        .call(reqwest::Method::GET, ApiPaths::BRIDGE_MANIFEST)
        .send()
        .await
        .unwrap()
        .status();

    assert_eq!(status, StatusCode::OK);
    assert!(started.elapsed() >= Duration::from_millis(400));
}
