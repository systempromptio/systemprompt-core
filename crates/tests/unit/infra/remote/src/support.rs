//! Shared helpers: in-memory wires and fresh transports.

use std::sync::LazyLock;
use systemprompt_remote::error::{RemoteError, RemoteResult};
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::noise::{HandshakeOptions, NoiseHandshake, NoisePattern, Transport};

use systemprompt_remote::RemoteProtocol;
use systemprompt_remote::session::Wire;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub const NOW: u64 = 1_800_000_000_000;
pub const SCHEME: &str = "fixture://pair#";

pub fn fixture_protocol() -> &'static RemoteProtocol {
    static PROTOCOL: LazyLock<RemoteProtocol> =
        LazyLock::new(|| RemoteProtocol::new(b"fixture-remote".to_vec(), SCHEME));
    &PROTOCOL
}

pub struct MemoryWire {
    tx: UnboundedSender<Vec<u8>>,
    rx: UnboundedReceiver<Vec<u8>>,
}

impl Wire for MemoryWire {
    async fn send(&mut self, message: Vec<u8>) -> RemoteResult<()> {
        self.tx
            .send(message)
            .map_err(|_| RemoteError::closed("gone"))
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        self.rx
            .recv()
            .await
            .ok_or_else(|| RemoteError::closed("gone"))
    }
}

impl MemoryWire {
    pub async fn next(&mut self) -> Vec<u8> {
        self.rx.recv().await.unwrap()
    }
}

// Why: two ends of one channel without a relay: (phone, desktop).
pub fn wires() -> (MemoryWire, MemoryWire) {
    let (to_desktop, desktop_rx) = unbounded_channel();
    let (to_phone, phone_rx) = unbounded_channel();
    (
        MemoryWire {
            tx: to_desktop,
            rx: phone_rx,
        },
        MemoryWire {
            tx: to_phone,
            rx: desktop_rx,
        },
    )
}

pub fn key() -> KeyPair {
    KeyPair::generate().unwrap()
}

pub fn handshake(
    pattern: NoisePattern,
    initiator: bool,
    own: &KeyPair,
    remote: Option<&KeyPair>,
) -> NoiseHandshake {
    NoiseHandshake::new(&HandshakeOptions {
        pattern,
        initiator,
        prologue: &fixture_protocol().prologue,
        static_key: own,
        remote_static: remote.map(|key| key.public),
        ephemeral: None,
    })
    .unwrap()
}

// Why: a fresh pair of transports, as a reconnect would produce: (initiator,
// responder).
pub fn transports() -> (Transport, Transport) {
    let (phone, desktop) = (key(), key());
    let mut initiator = handshake(NoisePattern::Ik, true, &phone, Some(&desktop));
    let mut responder = handshake(NoisePattern::Ik, false, &desktop, None);
    responder.read(&initiator.write(&[]).unwrap()).unwrap();
    initiator.read(&responder.write(&[]).unwrap()).unwrap();
    (initiator.split().unwrap(), responder.split().unwrap())
}
