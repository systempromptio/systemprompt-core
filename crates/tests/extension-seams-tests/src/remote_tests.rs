use systemprompt::remote_protocol::RemoteProtocol;
use systemprompt::remote_protocol::error::{RemoteError, RemoteResult};
use systemprompt::remote_protocol::ids::RemoteSessionId;
use systemprompt::remote_protocol::keys::{KeyPair, PublicKey};
use systemprompt::remote_protocol::pairing::{Pairing, PairingRequest, PairingToken, ShownPairing};
use systemprompt::remote_protocol::session::{
    AcceptPolicy, Accepted, PairInput, SessionOptions, Wire, accept, pair,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

const NOW: u64 = 1_800_000_000_000;

fn fixture() -> RemoteProtocol {
    RemoteProtocol::new(b"fixture".to_vec(), "fixture://pair#")
}

struct MemoryWire {
    tx: UnboundedSender<Vec<u8>>,
    rx: UnboundedReceiver<Vec<u8>>,
}

impl Wire for MemoryWire {
    async fn send(&mut self, message: Vec<u8>) -> RemoteResult<()> {
        self.tx
            .send(message)
            .map_err(|_gone| RemoteError::closed("gone"))
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        self.rx
            .recv()
            .await
            .ok_or_else(|| RemoteError::closed("gone"))
    }
}

fn wires() -> (MemoryWire, MemoryWire) {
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

struct Desk {
    protocol: RemoteProtocol,
    shown: ShownPairing,
}

impl AcceptPolicy for Desk {
    fn protocol(&self) -> &RemoteProtocol {
        &self.protocol
    }
    fn pairing(&self) -> Option<ShownPairing> {
        Some(self.shown.clone())
    }
    fn used(&self, _token: &PairingToken) -> bool {
        false
    }
    fn claim(&self, _token: &PairingToken) -> bool {
        true
    }
    fn device(&self, _phone: &PublicKey) -> bool {
        false
    }
    fn session(&self, _id: &RemoteSessionId, _phone: &PublicKey) -> Option<u32> {
        None
    }
    fn now(&self) -> u64 {
        NOW
    }
}

fn pairing(desktop: &KeyPair) -> Pairing {
    Pairing::create(PairingRequest {
        instance: "https://instance.example.test".to_owned(),
        desktop_key: desktop.public,
        now: NOW,
        ttl_ms: 60_000,
        relay: None,
    })
    .expect("pairing")
}

async fn handshake(
    desktop_protocol: RemoteProtocol,
    phone_protocol: &RemoteProtocol,
) -> (bool, bool) {
    let (mut phone_wire, mut desktop_wire) = wires();
    let desktop = KeyPair::generate().expect("desktop key");
    let phone = KeyPair::generate().expect("phone key");
    let pairing = pairing(&desktop);
    let desk = Desk {
        protocol: desktop_protocol,
        shown: pairing.shown(),
    };
    let desktop_side = tokio::spawn(async move {
        let first = desktop_wire.receive().await?;
        accept(
            &mut desktop_wire,
            &first,
            &desktop,
            &desk,
            SessionOptions::default(),
        )
        .await
    });
    let input = PairInput {
        protocol: phone_protocol,
        static_key: &phone,
        pairing: &pairing,
        now: NOW,
        options: SessionOptions::default(),
        versions: None,
    };
    let phone_paired = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        pair(&mut phone_wire, input),
    )
    .await
    .is_ok_and(|result| result.is_ok());
    drop(phone_wire);
    let desktop_paired = matches!(
        desktop_side.await.expect("desktop task"),
        Ok(Accepted::Paired { .. })
    );
    (phone_paired, desktop_paired)
}

#[tokio::test]
async fn a_host_supplied_prologue_completes_a_pairing() {
    assert_eq!(handshake(fixture(), &fixture()).await, (true, true));
}

#[tokio::test]
async fn peers_given_different_prologues_never_pair() {
    let other = RemoteProtocol::new(b"other".to_vec(), "fixture://pair#");
    let (phone, desktop) = handshake(other, &fixture()).await;
    assert!(!phone);
    assert!(!desktop);
}

#[test]
fn a_pairing_code_carries_the_host_scheme_and_refuses_another() {
    let desktop = KeyPair::generate().expect("desktop key");
    let value = pairing(&desktop);
    let code = value.encode(&fixture());
    assert!(code.starts_with("fixture://pair#"));
    assert_eq!(
        Pairing::parse(&code, &fixture(), NOW).expect("parsed"),
        value
    );
    let other = RemoteProtocol::new(b"fixture".to_vec(), "other://pair#");
    assert!(Pairing::parse(&code, &other, NOW).is_err());
}
