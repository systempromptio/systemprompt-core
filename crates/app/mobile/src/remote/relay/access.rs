//! The seam between the link and the network: claim a pairing token and dial
//! the relay's device socket.
//!
//! [`RelayAccess`] is what the link asks of the network;
//! [`WebRelay`](super::WebRelay) is the real one, tests use an in-memory relay.
//! A dialed socket is a pair of queues ([`PhoneRelaySocket`] on the link's
//! side, [`PhoneRelayEnd`] on the transport's), so the link's driver can wait
//! on the socket and its own commands at once without losing a message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::DeviceId;
use systemprompt_remote::error::{RemoteError, RemoteResult};
use systemprompt_remote::socket::RelayLink;
use systemprompt_remote_wire::ids::PeerId;
use systemprompt_traits::OwnedTask;
use tokio::sync::mpsc::{Receiver, Sender, channel};

use crate::remote::link::LinkFuture;

/// `POST /api/v1/relay/pairings/claim`: the phone redeeming a pairing token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayClaim {
    pub token: String,
    pub peer_id: PeerId,
    pub name: String,
}

/// The relay's answer to a claim: the phone's device and its socket credential.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayClaimed {
    pub device_id: DeviceId,
    pub peer_id: PeerId,
    pub credential: String,
}

impl Debug for RelayClaimed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayClaimed")
            .field("device_id", &self.device_id)
            .field("peer_id", &self.peer_id)
            .finish_non_exhaustive()
    }
}

/// A relay refusal's body: a stable key and a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayRefusalBody {
    pub error: String,
    pub message: String,
}

/// What the link asks of the network.
pub trait RelayAccess: Send + Sync + Debug {
    fn claim(&self, instance: &str, claim: RelayClaim) -> LinkFuture<'_, RelayClaimed>;

    fn dial(
        &self,
        instance: &str,
        credential: &str,
        peer: PeerId,
    ) -> LinkFuture<'_, PhoneRelaySocket>;

    // Why: an unpair ends the phone's relay device too; an access that cannot
    // reach the relay's device routes leaves it to the desktop's revoke.
    fn revoke(&self, _instance: &str, _device: &DeviceId, _bearer: &str) -> LinkFuture<'_, ()> {
        Box::pin(std::future::ready(Ok(())))
    }
}

/// The signed-in person's token, read when the phone unpairs.
pub trait PersonToken: Send + Sync + Debug {
    fn bearer(&self) -> Option<String>;
}

/// The link's side of a dialed relay socket, holding the transport's pump
/// when one carries it: releasing the socket stops the pump.
#[derive(Debug)]
pub struct PhoneRelaySocket {
    pub(super) outbound: Sender<Vec<u8>>,
    pub(super) inbound: Receiver<RemoteResult<Vec<u8>>>,
    pump: Option<OwnedTask<()>>,
}

/// The transport's side of a relay socket: what the phone sent, and the way
/// back.
#[derive(Debug)]
pub struct PhoneRelayEnd {
    sent: Receiver<Vec<u8>>,
    back: Sender<RemoteResult<Vec<u8>>>,
}

impl PhoneRelaySocket {
    #[must_use]
    pub fn open(capacity: usize) -> (Self, PhoneRelayEnd) {
        let (outbound, sent) = channel(capacity.max(1));
        let (back, inbound) = channel(capacity.max(1));
        (
            Self {
                outbound,
                inbound,
                pump: None,
            },
            PhoneRelayEnd { sent, back },
        )
    }

    pub(super) fn pumped_by(mut self, pump: OwnedTask<()>) -> Self {
        self.pump = Some(pump);
        self
    }
}

impl PhoneRelayEnd {
    pub async fn sent(&mut self) -> Option<Vec<u8>> {
        self.sent.recv().await
    }

    pub async fn deliver(&self, bytes: Vec<u8>) -> bool {
        self.back.send(Ok(bytes)).await.is_ok()
    }

    // Why: the socket's close reaches the link the way the protocol crate reads
    // it, as `Closed` with the reason `relay:<code>`.
    pub async fn close(&self, code: u16) {
        // Why: discard-ok: a link that already went away needs no close.
        let _gone = self
            .back
            .send(Err(RemoteError::closed(format!("relay:{code}"))))
            .await;
    }
}

impl RelayLink for PhoneRelaySocket {
    async fn send(&mut self, bytes: Vec<u8>) -> RemoteResult<()> {
        self.outbound.send(bytes).await.map_err(|error| {
            tracing::debug!(%error, "the relay socket is gone");
            RemoteError::closed("relay:1006")
        })
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        self.inbound
            .recv()
            .await
            .unwrap_or_else(|| Err(RemoteError::closed("relay:1006")))
    }
}
