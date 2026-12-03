//! A relay served on a real loopback port, and WebSocket clients for both
//! ends: the desktop with its person token, the phone with the credential a
//! pairing claim issued.

use std::net::SocketAddr;
use std::time::Duration;

use axum::http::{Method, StatusCode};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use systemprompt_relay::RelayLimits;
use systemprompt_relay::ids::PeerId;
use systemprompt_relay_entry::paths::{
    DESKTOP_SOCKET, DEVICE_SOCKET, PAIRING_CLAIM, PAIRINGS, PEER_HEADER, full,
};
use systemprompt_relay_entry::relay_router;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::support::{Relay, desktop_token, relay_with, send, with_bearer};

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(crate) const PATIENCE: Duration = Duration::from_secs(5);

/// One relay listening on a loopback port.
pub(crate) struct Served {
    pub(crate) relay: Relay,
    pub(crate) addr: SocketAddr,
}

pub(crate) async fn serve(users: &[&str], limits: RelayLimits) -> Served {
    let relay = relay_with(users, limits);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a loopback port");
    let addr = listener.local_addr().expect("a local address");
    let app = relay_router(relay.state.clone());
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve the relay");
    });
    Served { relay, addr }
}

async fn dial(
    addr: SocketAddr,
    path: &str,
    bearer: &str,
    peer: Option<PeerId>,
) -> Result<Socket, WsError> {
    let mut request = format!("ws://{addr}{}", full(path))
        .into_client_request()
        .expect("a socket request");
    let headers = request.headers_mut();
    headers.insert(
        "authorization",
        format!("Bearer {bearer}").parse().expect("a header value"),
    );
    if let Some(peer) = peer {
        headers.insert(PEER_HEADER, peer.to_hex().parse().expect("a header value"));
    }
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(socket, _response)| socket)
}

pub(crate) async fn desktop(served: &Served, owner: &str, peer: PeerId) -> Socket {
    dial(
        served.addr,
        DESKTOP_SOCKET,
        &desktop_token(owner),
        Some(peer),
    )
    .await
    .expect("the desktop socket opens")
}

pub(crate) async fn device(served: &Served, credential: &str) -> Result<Socket, WsError> {
    dial(served.addr, DEVICE_SOCKET, credential, None).await
}

pub(crate) async fn paired_phone(served: &Served, owner: &str, peer: PeerId) -> String {
    let created = with_bearer(
        &served.relay,
        Method::POST,
        PAIRINGS,
        &desktop_token(owner),
        None,
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let token = created.json()["token"]
        .as_str()
        .expect("a token")
        .to_owned();
    let body = json!({ "token": token, "peer_id": peer.to_hex(), "name": "Pixel" });
    let claimed = send(
        &served.relay,
        Method::POST,
        PAIRING_CLAIM,
        &[],
        Some(("application/json", body.to_string())),
    )
    .await;
    assert_eq!(claimed.status, StatusCode::CREATED, "{}", claimed.body);
    claimed.json()["credential"]
        .as_str()
        .expect("a credential")
        .to_owned()
}

pub(crate) async fn send_binary(socket: &mut Socket, bytes: Vec<u8>) {
    socket
        .send(Message::Binary(bytes.into()))
        .await
        .expect("the frame is written");
}

/// The next binary frame, answering nothing else.
pub(crate) async fn next_binary(socket: &mut Socket) -> Vec<u8> {
    tokio::time::timeout(PATIENCE, async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Binary(bytes))) => return bytes.to_vec(),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {},
                other => panic!("expected a binary frame, got {other:?}"),
            }
        }
    })
    .await
    .expect("a binary frame in time")
}

/// The close frame the relay sends, skipping what it sent before it.
pub(crate) async fn close_code(socket: &mut Socket) -> u16 {
    tokio::time::timeout(PATIENCE, async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Close(Some(CloseFrame { code, .. })))) => return u16::from(code),
                Some(Ok(_)) => {},
                other => panic!("expected a close frame, got {other:?}"),
            }
        }
    })
    .await
    .expect("a close frame in time")
}
