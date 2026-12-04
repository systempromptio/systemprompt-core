//! [`WebRelay`]: the relay over the network, a JSON claim and a WebSocket.
//!
//! The claim is a `POST` with the platform's HTTP client, https only unless
//! the instance is plain http (which a pairing code names on loopback only).
//! The device socket is a WebSocket over TCP, wrapped in TLS checked by the
//! platform's certificate verifier for `wss`, with the device credential as
//! its bearer token. A pump task moves binary messages between the socket and
//! the link's queues and turns the relay's close into `relay:<code>`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::ServerName;
use rustls_platform_verifier::ConfigVerifierExt;
use systemprompt_identifiers::DeviceId;
use systemprompt_models::net::HTTP_DEFAULT_TIMEOUT;
use systemprompt_remote::socket::{PEER_HEADER, RELAY_BASE_PATH, RelayEnd, relay_url};
use systemprompt_remote_wire::ids::PeerId;
use systemprompt_traits::OwnedTask;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::AUTHORIZATION;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue, Request};
use tokio_tungstenite::tungstenite::{Error as SocketError, Message};
use url::Url;

use super::access::{
    PhoneRelayEnd, PhoneRelaySocket, RelayAccess, RelayClaim, RelayClaimed, RelayRefusalBody,
};
use super::faults::claim_refusal;
use crate::remote::link::{LinkFault, LinkFuture};
use crate::runtime;

const CLAIM_PATH: &str = "/pairings/claim";
const DEVICES_PATH: &str = "/devices";
const QUEUE: usize = 64;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const NO_STATUS: u16 = 1005;
const ABNORMAL: u16 = 1006;

/// The relay of the paired instance, reached over the network.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebRelay;

impl RelayAccess for WebRelay {
    fn claim(&self, instance: &str, claim: RelayClaim) -> LinkFuture<'_, RelayClaimed> {
        let instance = instance.to_owned();
        Box::pin(async move { claim_token(&instance, &claim).await })
    }

    fn dial(
        &self,
        instance: &str,
        credential: &str,
        peer: PeerId,
    ) -> LinkFuture<'_, PhoneRelaySocket> {
        let request = socket_request(instance, credential, peer);
        Box::pin(async move { dial(request?).await })
    }

    fn revoke(&self, instance: &str, device: &DeviceId, bearer: &str) -> LinkFuture<'_, ()> {
        let base = instance.trim_end_matches('/');
        let url = format!("{base}{RELAY_BASE_PATH}{DEVICES_PATH}/{}", device.as_str());
        let bearer = bearer.to_owned();
        Box::pin(async move { revoke_device(&url, &bearer).await })
    }
}

fn client_for(url: &str) -> Result<reqwest::Client, LinkFault> {
    reqwest::Client::builder()
        .https_only(url.starts_with("https:"))
        .connect_timeout(HTTP_DEFAULT_TIMEOUT)
        .build()
        .map_err(|error| {
            tracing::warn!(%error, "the relay client could not be built");
            LinkFault::Network
        })
}

// Why: a device the relay no longer holds (404) is already revoked.
async fn revoke_device(url: &str, bearer: &str) -> Result<(), LinkFault> {
    let response = client_for(url)?
        .delete(url)
        .bearer_auth(bearer)
        .send()
        .await
        .map_err(|error| {
            tracing::debug!(%error, "the relay could not be reached to revoke");
            LinkFault::Network
        })?;
    let status = response.status();
    if status.is_success() || status == reqwest::StatusCode::NOT_FOUND {
        return Ok(());
    }
    Err(LinkFault::Relay {
        status: status.as_u16(),
    })
}

async fn claim_token(instance: &str, claim: &RelayClaim) -> Result<RelayClaimed, LinkFault> {
    let base = instance.trim_end_matches('/');
    let http = client_for(base)?;
    let response = http
        .post(format!("{base}{RELAY_BASE_PATH}{CLAIM_PATH}"))
        .json(claim)
        .send()
        .await
        .map_err(|error| {
            tracing::debug!(%error, "the relay could not be reached to claim");
            LinkFault::Network
        })?;
    let status = response.status();
    if status.is_success() {
        return response.json::<RelayClaimed>().await.map_err(|error| {
            tracing::debug!(%error, "the relay's claim answer did not decode");
            LinkFault::Malformed
        });
    }
    let key = response
        .json::<RelayRefusalBody>()
        .await
        .map(|body| body.error)
        .unwrap_or_default();
    Err(claim_refusal(status.as_u16(), &key))
}

fn socket_request(
    instance: &str,
    credential: &str,
    peer: PeerId,
) -> Result<Request<()>, LinkFault> {
    let mut request = relay_url(instance, RelayEnd::Device)
        .into_client_request()
        .map_err(|_unusable| LinkFault::Network)?;
    let bearer = HeaderValue::from_str(&format!("Bearer {credential}"))
        .map_err(|_unusable| LinkFault::Malformed)?;
    let peer = HeaderValue::from_str(&peer.to_hex()).map_err(|_unusable| LinkFault::Malformed)?;
    let headers = request.headers_mut();
    headers.insert(AUTHORIZATION, bearer);
    headers.insert(HeaderName::from_static(PEER_HEADER), peer);
    Ok(request)
}

async fn dial(request: Request<()>) -> Result<PhoneRelaySocket, LinkFault> {
    let url = Url::parse(&request.uri().to_string()).map_err(|_unusable| LinkFault::Network)?;
    let host = url.host_str().ok_or(LinkFault::Network)?.to_owned();
    let port = url.port_or_known_default().ok_or(LinkFault::Network)?;
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host.as_str(), port)))
        .await
        .map_err(|_late| LinkFault::Network)?
        .map_err(|_unreachable| LinkFault::Network)?;
    let runtime = runtime::runtime().map_err(|error| {
        tracing::warn!(%error, "no runtime to run the relay socket on");
        LinkFault::Network
    })?;
    let (socket, end) = PhoneRelaySocket::open(QUEUE);
    let carried = match url.scheme() {
        "wss" => {
            let tls = secure(&host, tcp).await?;
            spawn_pump(runtime, pump(upgrade(request, tls).await?, end))
        },
        "ws" => spawn_pump(runtime, pump(upgrade(request, tcp).await?, end)),
        _ => return Err(LinkFault::Network),
    };
    Ok(socket.pumped_by(carried))
}

fn spawn_pump(runtime: &Runtime, work: impl Future<Output = ()> + Send + 'static) -> OwnedTask<()> {
    let _entered = runtime.enter();
    OwnedTask::spawn("mobile-relay-pump", work)
}

async fn secure(
    host: &str,
    tcp: TcpStream,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, LinkFault> {
    let mut config = rustls::ClientConfig::with_platform_verifier()
        .map_err(|_unavailable| LinkFault::Network)?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let name = ServerName::try_from(host.to_owned()).map_err(|_unusable| LinkFault::Network)?;
    tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .map_err(|_refused| LinkFault::Network)
}

async fn upgrade<S>(request: Request<()>, stream: S) -> Result<WebSocketStream<S>, LinkFault>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    tokio_tungstenite::client_async(request, stream)
        .await
        .map(|(socket, _response)| socket)
        .map_err(|error| match error {
            SocketError::Http(response) => LinkFault::Relay {
                status: response.status().as_u16(),
            },
            _ => LinkFault::Network,
        })
}

// Why: one binary message is one envelope; text and pings carry nothing for the
// link (tungstenite answers pings itself).
async fn pump<S>(socket: WebSocketStream<S>, mut end: PhoneRelayEnd)
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let (mut sink, mut stream) = socket.split();
    loop {
        tokio::select! {
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Binary(bytes))) => {
                    if !end.deliver(bytes.to_vec()).await {
                        break;
                    }
                },
                Some(Ok(Message::Close(frame))) => {
                    end.close(frame.map_or(NO_STATUS, |frame| u16::from(frame.code))).await;
                    break;
                },
                Some(Ok(_)) => {},
                Some(Err(_)) | None => {
                    end.close(ABNORMAL).await;
                    break;
                },
            },
            outgoing = end.sent() => if let Some(bytes) = outgoing {
                if sink.send(Message::Binary(bytes.into())).await.is_err() {
                    end.close(ABNORMAL).await;
                    break;
                }
            } else {
                // Why: discard-ok: the link already let the socket go.
                let _closed = sink.close().await;
                break;
            },
        }
    }
}
