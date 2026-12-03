use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use systemprompt_models::auth::JwtAudience;
use systemprompt_relay::ids::PeerId;
use systemprompt_relay_entry::auth::verify_device;
use systemprompt_relay_entry::mobile::REDIRECT_URI;
use systemprompt_relay_entry::mobile::params::{challenge_of, percent_encode};
use systemprompt_relay_entry::paths::{
    DEVICES, MOBILE_AUTHORIZE, MOBILE_DECISION, MOBILE_DISCOVERY, MOBILE_REFRESH, MOBILE_REVOKE,
    MOBILE_SESSION, MOBILE_TOKEN,
};

use crate::support::{Answer, Relay, desktop_token, person_token, relay, send, with_bearer};

/// One phone's PKCE verifier, `state` and peer.
struct Phone {
    verifier: String,
    state: String,
    peer: PeerId,
}

impl Phone {
    fn new(byte: u8) -> Self {
        Self {
            verifier: format!("verifier-{byte:03}-{}", "v".repeat(40)),
            state: format!("state-{byte:03}-{}", "s".repeat(32)),
            peer: PeerId::from_bytes([byte; 16]),
        }
    }

    fn authorize_path(&self) -> String {
        format!(
            "{MOBILE_AUTHORIZE}?redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}&device_name=Pixel%209",
            percent_encode(REDIRECT_URI),
            challenge_of(&self.verifier),
            self.state,
        )
    }
}

fn cookie(name: &str) -> String {
    let session = person_token(name, JwtAudience::FIRST_PARTY.to_vec(), true);
    format!("theme=dark; access_token={session}")
}

fn request_token(page: &str) -> String {
    let field = r#"name="request" value=""#;
    let start = page.find(field).expect("a request field") + field.len();
    page[start..].split('"').next().expect("a value").to_owned()
}

fn query_value(location: &str, key: &str) -> Option<String> {
    location
        .split_once('?')?
        .1
        .split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{key}=")))
        .map(str::to_owned)
}

async fn decide(relay: &Relay, owner: &str, request: &str, decision: &str) -> Answer {
    let cookie = cookie(owner);
    let form = format!("request={request}&decision={decision}");
    send(
        relay,
        Method::POST,
        MOBILE_DECISION,
        &[("cookie", &cookie)],
        Some(("application/x-www-form-urlencoded", form)),
    )
    .await
}

async fn approved_code(relay: &Relay, owner: &str, phone: &Phone) -> String {
    let cookie = cookie(owner);
    let page = send(
        relay,
        Method::GET,
        &phone.authorize_path(),
        &[("cookie", &cookie)],
        None,
    )
    .await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    let answer = decide(relay, owner, &request_token(&page.body), "allow").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert!(answer.location().starts_with(REDIRECT_URI));
    assert_eq!(
        query_value(answer.location(), "state").as_deref(),
        Some(phone.state.as_str())
    );
    query_value(answer.location(), "code").expect("a code")
}

async fn exchange(relay: &Relay, code: &str, verifier: &str, peer: PeerId) -> Answer {
    let body = json!({ "code": code, "code_verifier": verifier, "peer_id": peer.to_hex() });
    send(
        relay,
        Method::POST,
        MOBILE_TOKEN,
        &[],
        Some(("application/json", body.to_string())),
    )
    .await
}

async fn sign_in(relay: &Relay, owner: &str, phone: &Phone) -> Value {
    let code = approved_code(relay, owner, phone).await;
    let answer = exchange(relay, &code, &phone.verifier, phone.peer).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    answer.json()
}

#[tokio::test]
async fn a_signed_out_browser_is_sent_through_the_login_and_back() {
    let relay = relay(&["alice"]);
    let answer = send(
        &relay,
        Method::GET,
        &Phone::new(1).authorize_path(),
        &[],
        None,
    )
    .await;
    assert_eq!(answer.status, StatusCode::TEMPORARY_REDIRECT);
    assert!(
        answer
            .location()
            .starts_with("/admin/login?redirect=%2Fapi%2Fv1%2Frelay%2Fmobile%2Fauthorize")
    );
    let bad = send(&relay, Method::GET, MOBILE_AUTHORIZE, &[], None).await;
    assert_eq!(
        bad.status,
        StatusCode::BAD_REQUEST,
        "a malformed request never reaches the login"
    );
}

#[tokio::test]
async fn a_bearer_token_or_a_non_browser_session_never_opens_the_consent_page() {
    let relay = relay(&["alice"]);
    let phone = Phone::new(1);
    let bearer = format!("Bearer {}", desktop_token("alice"));
    let with_bearer = send(
        &relay,
        Method::GET,
        &phone.authorize_path(),
        &[("authorization", &bearer)],
        None,
    )
    .await;
    assert_eq!(with_bearer.status, StatusCode::TEMPORARY_REDIRECT);
    let api_cookie = format!(
        "access_token={}",
        person_token("alice", JwtAudience::FIRST_PARTY.to_vec(), false)
    );
    let not_browser = send(
        &relay,
        Method::GET,
        &phone.authorize_path(),
        &[("cookie", &api_cookie)],
        None,
    )
    .await;
    assert_eq!(not_browser.status, StatusCode::TEMPORARY_REDIRECT);
}

#[tokio::test]
async fn the_whole_sign_in_gives_a_device_the_desktop_lists_and_unpairing_ends_it() {
    let relay = relay(&["alice"]);
    let signed = sign_in(&relay, "alice", &Phone::new(1)).await;
    let credential = signed["credential"]
        .as_str()
        .expect("a credential")
        .to_owned();
    let token = signed["token"].as_str().expect("a token").to_owned();
    let device = signed["device_id"].as_str().expect("a device").to_owned();
    assert_eq!(signed["account"]["id"], "alice");
    assert!(
        verify_device(&relay.state.device_verifiers, &credential)
            .await
            .is_ok()
    );
    let session = with_bearer(&relay, Method::GET, MOBILE_SESSION, &token, None).await;
    assert_eq!(session.status, StatusCode::OK, "{}", session.body);
    assert_eq!(session.json()["device_id"], Value::String(device.clone()));
    let refreshed = with_bearer(&relay, Method::POST, MOBILE_REFRESH, &credential, None).await;
    assert_eq!(refreshed.status, StatusCode::OK);
    let listed = with_bearer(&relay, Method::GET, DEVICES, &desktop_token("alice"), None).await;
    assert_eq!(listed.json()[0]["name"], "Pixel 9");
    let unpaired = with_bearer(
        &relay,
        Method::DELETE,
        &format!("{DEVICES}/{device}"),
        &desktop_token("alice"),
        None,
    )
    .await;
    assert_eq!(unpaired.status, StatusCode::NO_CONTENT);
    for answer in [
        with_bearer(&relay, Method::GET, MOBILE_SESSION, &token, None).await,
        with_bearer(&relay, Method::POST, MOBILE_REFRESH, &credential, None).await,
    ] {
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    assert!(
        verify_device(&relay.state.device_verifiers, &credential)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_phone_signs_itself_out_with_its_credential() {
    let relay = relay(&["alice"]);
    let signed = sign_in(&relay, "alice", &Phone::new(1)).await;
    let credential = signed["credential"]
        .as_str()
        .expect("a credential")
        .to_owned();
    let out = with_bearer(&relay, Method::POST, MOBILE_REVOKE, &credential, None).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    let again = with_bearer(&relay, Method::POST, MOBILE_REVOKE, &credential, None).await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_wrong_verifier_spends_the_code_and_a_second_use_revokes_the_first_device() {
    let relay = relay(&["alice"]);
    let phone = Phone::new(1);
    let code = approved_code(&relay, "alice", &phone).await;
    let wrong = exchange(&relay, &code, &"w".repeat(43), phone.peer).await;
    assert_eq!(wrong.json()["error"], "invalid_grant");
    assert_eq!(
        exchange(&relay, &code, &phone.verifier, phone.peer)
            .await
            .json()["error"],
        "invalid_grant"
    );

    let second = Phone::new(2);
    let code = approved_code(&relay, "alice", &second).await;
    let first = exchange(&relay, &code, &second.verifier, second.peer)
        .await
        .json();
    let credential = first["credential"]
        .as_str()
        .expect("a credential")
        .to_owned();
    let replay = exchange(&relay, &code, &second.verifier, second.peer).await;
    assert_eq!(replay.json()["error"], "invalid_grant");
    assert!(
        verify_device(&relay.state.device_verifiers, &credential)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn deny_answers_access_denied_and_a_decision_is_taken_once_by_its_person() {
    let relay = relay(&["alice", "bob"]);
    let phone = Phone::new(1);
    let alice = cookie("alice");
    let page = send(
        &relay,
        Method::GET,
        &phone.authorize_path(),
        &[("cookie", &alice)],
        None,
    )
    .await;
    let request = request_token(&page.body);
    assert_eq!(
        decide(&relay, "bob", &request, "allow").await.status,
        StatusCode::BAD_REQUEST
    );
    let denied = decide(&relay, "alice", &request, "deny").await;
    assert_eq!(denied.status, StatusCode::SEE_OTHER);
    assert_eq!(
        query_value(denied.location(), "error").as_deref(),
        Some("access_denied")
    );
    assert_eq!(
        decide(&relay, "alice", &request, "allow").await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn an_account_no_longer_active_cannot_refresh() {
    let relay = relay(&["alice"]);
    let signed = sign_in(&relay, "alice", &Phone::new(1)).await;
    let credential = signed["credential"]
        .as_str()
        .expect("a credential")
        .to_owned();
    relay.store.deactivate(&crate::support::user("alice"));
    let refused = with_bearer(&relay, Method::POST, MOBILE_REFRESH, &credential, None).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn discovery_names_every_route_and_s256() {
    let relay = relay(&[]);
    let discovery = send(&relay, Method::GET, MOBILE_DISCOVERY, &[], None)
        .await
        .json();
    assert_eq!(discovery["redirect_uri"], REDIRECT_URI);
    assert_eq!(discovery["token_path"], "/api/v1/relay/mobile/token");
    assert_eq!(discovery["device_socket_path"], "/api/v1/relay/device");
    assert_eq!(discovery["code_challenge_methods"], json!(["S256"]));
}
