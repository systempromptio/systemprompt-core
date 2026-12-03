use axum::http::{Method, StatusCode};
use serde_json::json;
use systemprompt_relay::ids::RelayDeviceId;
use systemprompt_relay_entry::auth::{RelayAuthError, verify_device};
use systemprompt_relay_entry::paths::{DEVICES, PAIRING_CLAIM, PAIRINGS};

use crate::support::{Relay, desktop_token, peer, relay, send, with_bearer};

async fn pair(relay: &Relay, owner: &str) -> String {
    let created = with_bearer(relay, Method::POST, PAIRINGS, &desktop_token(owner), None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    created.json()["token"]
        .as_str()
        .expect("a token")
        .to_owned()
}

async fn claim(relay: &Relay, token: &str, byte: u8) -> crate::support::Answer {
    let body = json!({ "token": token, "peer_id": peer(byte).to_hex(), "name": " Pixel " });
    send(
        relay,
        Method::POST,
        PAIRING_CLAIM,
        &[],
        Some(("application/json", body.to_string())),
    )
    .await
}

#[tokio::test]
async fn a_desktop_pairs_a_phone_which_then_opens_its_socket() {
    let relay = relay(&["alice"]);
    let token = pair(&relay, "alice").await;
    let claimed = claim(&relay, &token, 2).await;
    assert_eq!(claimed.status, StatusCode::CREATED, "{}", claimed.body);
    let credential = claimed.json()["credential"]
        .as_str()
        .expect("a credential")
        .to_owned();
    let device = verify_device(&relay.state.device_verifiers, &credential)
        .await
        .expect("the credential opens the device socket");
    assert_eq!(device.peer, peer(2));
    let listed = with_bearer(&relay, Method::GET, DEVICES, &desktop_token("alice"), None).await;
    let devices = listed.json();
    assert_eq!(devices.as_array().map(Vec::len), Some(1));
    assert_eq!(devices[0]["name"], "Pixel");
    assert_eq!(devices[0]["online"], false);
}

#[tokio::test]
async fn a_pairing_token_is_redeemed_once_and_expires() {
    let relay = relay(&["alice"]);
    let token = pair(&relay, "alice").await;
    assert_eq!(claim(&relay, &token, 2).await.status, StatusCode::CREATED);
    let again = claim(&relay, &token, 3).await;
    assert_eq!(again.status, StatusCode::GONE);
    assert_eq!(again.json()["error"], "pairing_used");
    let late = pair(&relay, "alice").await;
    relay.clock.advance(chrono::Duration::minutes(6));
    assert_eq!(
        claim(&relay, &late, 4).await.json()["error"],
        "pairing_expired"
    );
    assert_eq!(
        claim(&relay, "sprp1_nope", 5).await.json()["error"],
        "pairing_unknown"
    );
}

#[tokio::test]
async fn every_desktop_route_refuses_a_missing_or_foreign_token() {
    let relay = relay(&["alice"]);
    for path in [PAIRINGS, DEVICES] {
        let method = if path == PAIRINGS {
            Method::POST
        } else {
            Method::GET
        };
        let bare = send(&relay, method.clone(), path, &[], None).await;
        assert_eq!(bare.status, StatusCode::UNAUTHORIZED);
        let forged = with_bearer(&relay, method, path, "sprd1_not-a-person", None).await;
        assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn open_pairings_are_capped_per_person() {
    let relay = relay(&["alice"]);
    for _ in 0..5 {
        pair(&relay, "alice").await;
    }
    let refused = with_bearer(
        &relay,
        Method::POST,
        PAIRINGS,
        &desktop_token("alice"),
        None,
    )
    .await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn revoking_a_phone_ends_its_credential_and_another_person_cannot() {
    let relay = relay(&["alice", "bob"]);
    let token = pair(&relay, "alice").await;
    let claimed = claim(&relay, &token, 2).await.json();
    let device = claimed["device_id"]
        .as_str()
        .expect("a device id")
        .to_owned();
    let credential = claimed["credential"]
        .as_str()
        .expect("a credential")
        .to_owned();
    let path = format!("{DEVICES}/{device}");
    let foreign = with_bearer(&relay, Method::DELETE, &path, &desktop_token("bob"), None).await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);
    let revoked = with_bearer(&relay, Method::DELETE, &path, &desktop_token("alice"), None).await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    assert!(matches!(
        verify_device(&relay.state.device_verifiers, &credential).await,
        Err(RelayAuthError::UnknownDevice)
    ));
    let unknown = format!("{DEVICES}/{}", RelayDeviceId::generate());
    let missing = with_bearer(
        &relay,
        Method::DELETE,
        &unknown,
        &desktop_token("alice"),
        None,
    )
    .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_claim_with_an_unknown_field_or_a_control_character_is_refused() {
    let relay = relay(&["alice"]);
    let token = pair(&relay, "alice").await;
    let extra = json!({ "token": token, "peer_id": peer(2).to_hex(), "admin": true });
    let answer = send(
        &relay,
        Method::POST,
        PAIRING_CLAIM,
        &[],
        Some(("application/json", extra.to_string())),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    let control = json!({ "token": token, "peer_id": peer(2).to_hex(), "name": "a\u{7}b" });
    let answer = send(
        &relay,
        Method::POST,
        PAIRING_CLAIM,
        &[],
        Some(("application/json", control.to_string())),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}
