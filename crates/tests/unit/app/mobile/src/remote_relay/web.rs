//! The network relay over loopback: the claim against a stub relay, and the
//! device socket's bearer, peer header, binary messages and close code.

use futures_util::{SinkExt, StreamExt};
use systemprompt_mobile::{LinkFault, PairingRejection, RelayAccess, RelayClaim, WebRelay};
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::socket::RelayLink;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn claim(peer: systemprompt_remote_wire::ids::PeerId) -> RelayClaim {
    RelayClaim {
        token: format!("sprp1_{}", "A".repeat(43)),
        peer_id: peer,
        name: "Pixel".to_owned(),
    }
}

#[tokio::test]
async fn a_claim_redeems_the_token_for_a_credential_or_names_the_refusal() {
    let server = MockServer::start().await;
    let peer = KeyPair::generate().expect("a key").public.peer_id();
    Mock::given(method("POST"))
        .and(path("/api/v1/relay/pairings/claim"))
        .and(body_partial_json(
            serde_json::json!({"name": "Pixel", "peer_id": peer.to_hex()}),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "device_id": "0b6f3c1e-5d1c-4a43-9d0e-2b0c4c7f9a11",
            "peer_id": peer.to_hex(),
            "credential": "sprd1_issued",
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let claimed = WebRelay
        .claim(&server.uri(), claim(peer))
        .await
        .expect("claims");
    assert_eq!(claimed.credential, "sprd1_issued");
    assert_eq!(claimed.peer_id, peer);

    Mock::given(method("POST"))
        .and(path("/api/v1/relay/pairings/claim"))
        .respond_with(ResponseTemplate::new(410).set_body_json(serde_json::json!({
            "error": "pairing_used", "message": "the pairing token was already used",
        })))
        .mount(&server)
        .await;
    assert_eq!(
        WebRelay.claim(&server.uri(), claim(peer)).await.map(|_| ()),
        Err(LinkFault::PairingRejected {
            rejection: PairingRejection::Used
        })
    );
}

#[tokio::test]
async fn the_device_socket_carries_binary_envelopes_and_the_relay_close_code() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("binds");
    let address = listener.local_addr().expect("an address");
    let peer = KeyPair::generate().expect("a key").public.peer_id();
    let expected_peer = peer.to_hex();
    let relay = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.expect("accepts");
        let check = |request: &Request, response: Response| {
            let header = |name: &str| {
                request
                    .headers()
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
            };
            assert_eq!(request.uri().path(), "/api/v1/relay/device");
            assert_eq!(
                header("authorization").as_deref(),
                Some("Bearer sprd1_issued")
            );
            assert_eq!(header("x-relay-peer"), Some(expected_peer.clone()));
            Ok(response)
        };
        let mut socket = tokio_tungstenite::accept_hdr_async(tcp, check)
            .await
            .expect("upgrades");
        let Some(Ok(Message::Binary(bytes))) = socket.next().await else {
            panic!("no envelope");
        };
        socket.send(Message::Binary(bytes)).await.expect("echoes");
        socket
            .close(Some(CloseFrame {
                code: CloseCode::from(4000),
                reason: "lifetime".into(),
            }))
            .await
            .expect("closes");
    });
    let instance = format!("http://{address}");
    let mut socket = WebRelay
        .dial(&instance, "sprd1_issued", peer)
        .await
        .expect("dials");
    socket.send(vec![1, 2, 3]).await.expect("sends");
    assert_eq!(socket.receive().await.expect("echoed"), vec![1, 2, 3]);
    let closed = socket.receive().await.expect_err("closed");
    assert_eq!(closed.to_string(), "closed: relay:4000");
    relay.await.expect("the relay ran");
}

#[tokio::test]
async fn a_revoke_deletes_the_device_with_the_person_token() {
    let server = MockServer::start().await;
    let device = systemprompt_identifiers::DeviceId::try_new("dev-1").expect("an id");
    let gone = systemprompt_identifiers::DeviceId::try_new("dev-2").expect("an id");
    let broken = systemprompt_identifiers::DeviceId::try_new("dev-3").expect("an id");
    for (id, status) in [("dev-1", 204), ("dev-2", 404), ("dev-3", 500)] {
        Mock::given(method("DELETE"))
            .and(path(format!("/api/v1/relay/devices/{id}")))
            .and(header("authorization", "Bearer person-jwt"))
            .respond_with(ResponseTemplate::new(status))
            .expect(1)
            .mount(&server)
            .await;
    }
    let relay = WebRelay;
    let base = server.uri();
    assert_eq!(relay.revoke(&base, &device, "person-jwt").await, Ok(()));
    assert_eq!(relay.revoke(&base, &gone, "person-jwt").await, Ok(()));
    assert_eq!(
        relay.revoke(&base, &broken, "person-jwt").await,
        Err(LinkFault::Relay { status: 500 })
    );
}
