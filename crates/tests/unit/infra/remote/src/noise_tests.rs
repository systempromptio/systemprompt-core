//! The published Noise vectors and the channel's failure modes.

use serde::Deserialize;
use systemprompt_remote::keys::{KeyPair, SecretKey};
use systemprompt_remote::noise::{HandshakeOptions, NoiseHandshake, NoisePattern, Transport};
use systemprompt_remote::{DecryptStage, RemoteError};

use super::support::{handshake, key};

#[derive(Deserialize)]
struct Fixture {
    vectors: Vec<Vector>,
}

#[derive(Deserialize)]
struct Message {
    payload: String,
    ciphertext: String,
}

#[derive(Deserialize)]
struct Vector {
    source: String,
    protocol: String,
    init_prologue: String,
    init_static: String,
    init_ephemeral: String,
    init_remote_static: Option<String>,
    resp_prologue: String,
    resp_static: String,
    resp_ephemeral: String,
    handshake_hash: Option<String>,
    messages: Vec<Message>,
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn secret(text: &str) -> SecretKey {
    SecretKey::from_slice(&unhex(text)).unwrap()
}

enum Side {
    Shaking(Box<NoiseHandshake>),
    Done(Transport),
}

impl Side {
    fn send(&mut self, payload: &[u8]) -> Vec<u8> {
        match self {
            Self::Shaking(state) => state.write(payload).unwrap(),
            Self::Done(transport) => transport.encrypt(payload).unwrap(),
        }
    }

    fn receive(&mut self, ciphertext: &[u8]) -> Vec<u8> {
        match self {
            Self::Shaking(state) => state.read(ciphertext).unwrap(),
            Self::Done(transport) => transport.decrypt(ciphertext).unwrap(),
        }
    }

    fn settle(self) -> Self {
        match self {
            Self::Shaking(state) if state.is_finished() => Self::Done((*state).split().unwrap()),
            other => other,
        }
    }
}

fn run(vector: &Vector) {
    let pattern = if vector.protocol.contains("_IK_") {
        NoisePattern::Ik
    } else {
        NoisePattern::Xx
    };
    let init_static = KeyPair::from_secret(secret(&vector.init_static)).unwrap();
    let resp_static = KeyPair::from_secret(secret(&vector.resp_static)).unwrap();
    let (init_prologue, resp_prologue) =
        (unhex(&vector.init_prologue), unhex(&vector.resp_prologue));
    let (init_e, resp_e) = (
        secret(&vector.init_ephemeral),
        secret(&vector.resp_ephemeral),
    );
    let remote = vector
        .init_remote_static
        .as_deref()
        .map(|text| systemprompt_remote::PublicKey::from_slice(&unhex(text)).unwrap());
    let initiator = NoiseHandshake::new(&HandshakeOptions {
        pattern,
        initiator: true,
        prologue: &init_prologue,
        static_key: &init_static,
        remote_static: remote,
        ephemeral: Some(&init_e),
    })
    .unwrap();
    let responder = NoiseHandshake::new(&HandshakeOptions {
        pattern,
        initiator: false,
        prologue: &resp_prologue,
        static_key: &resp_static,
        remote_static: None,
        ephemeral: Some(&resp_e),
    })
    .unwrap();
    let mut hashes = None;
    let mut sides = [
        Side::Shaking(Box::new(initiator)),
        Side::Shaking(Box::new(responder)),
    ];
    for (index, message) in vector.messages.iter().enumerate() {
        let payload = unhex(&message.payload);
        let (sender, receiver) = if index % 2 == 0 { (0, 1) } else { (1, 0) };
        let ciphertext = sides[sender].send(&payload);
        assert_eq!(
            hex(&ciphertext),
            message.ciphertext,
            "{} {} message {index}",
            vector.source,
            vector.protocol
        );
        assert_eq!(sides[receiver].receive(&ciphertext), payload);
        if hashes.is_none()
            && let (Side::Shaking(a), Side::Shaking(b)) = (&sides[0], &sides[1])
            && a.is_finished()
            && b.is_finished()
        {
            hashes = Some((a.hash(), b.hash(), b.remote_static()));
        }
        sides = sides.map(Side::settle);
    }
    let (first, second, remote_static) = hashes.unwrap();
    assert!(matches!(sides, [Side::Done(_), Side::Done(_)]));
    if let Some(expected) = &vector.handshake_hash {
        assert_eq!(&hex(&first), expected);
    }
    assert_eq!(first, second);
    assert_eq!(remote_static, Some(init_static.public));
    if let [Side::Done(a), Side::Done(_)] = &sides {
        assert_eq!(a.hash(), first.as_slice());
    }
}

#[test]
fn the_published_vectors_of_every_source_pass_byte_for_byte() {
    let fixture: Fixture =
        serde_json::from_str(include_str!("fixtures/noise-vectors.json")).unwrap();
    assert_eq!(fixture.vectors.len(), 6);
    let names: std::collections::HashSet<String> = fixture
        .vectors
        .iter()
        .map(|vector| format!("{} {}", vector.source, vector.protocol))
        .collect();
    assert_eq!(names.len(), 6);
    for vector in &fixture.vectors {
        run(vector);
    }
}

#[test]
fn a_tampered_handshake_message_fails_to_decrypt_and_leaves_the_state() {
    let (a, b) = (key(), key());
    let mut initiator = handshake(NoisePattern::Xx, true, &a, None);
    let mut responder = handshake(NoisePattern::Xx, false, &b, None);
    responder.read(&initiator.write(&[]).unwrap()).unwrap();
    let second = responder.write(&[1, 2, 3]).unwrap();
    let mut tampered = second.clone();
    tampered[40] ^= 1;
    assert_eq!(
        initiator.read(&tampered).unwrap_err(),
        RemoteError::Decrypt {
            stage: DecryptStage::Handshake
        }
    );
    assert_eq!(initiator.read(&second).unwrap(), vec![1, 2, 3]);
}

#[test]
fn ik_against_the_wrong_responder_key_fails_on_the_responder() {
    let (a, b) = (key(), key());
    let mut initiator = handshake(NoisePattern::Ik, true, &a, Some(&b));
    let mut other = handshake(NoisePattern::Ik, false, &key(), None);
    let error = other.read(&initiator.write(&[]).unwrap()).unwrap_err();
    assert_eq!(
        error,
        RemoteError::Decrypt {
            stage: DecryptStage::Handshake
        }
    );
}

#[test]
fn ik_needs_the_responder_key() {
    let a = key();
    let error = NoiseHandshake::new(&HandshakeOptions {
        pattern: NoisePattern::Ik,
        initiator: true,
        prologue: b"",
        static_key: &a,
        remote_static: None,
        ephemeral: None,
    })
    .unwrap_err();
    assert_eq!(
        error,
        RemoteError::handshake("IK needs the responder's static key")
    );
}

#[test]
fn transport_rejects_replays_and_reorders_and_survives_a_forgery() {
    let (mut a, mut b) = super::support::transports();
    let first = a.encrypt(&[1]).unwrap();
    let second = a.encrypt(&[2]).unwrap();
    assert!(b.decrypt(&second).unwrap_err().is_decrypt());
    assert_eq!(b.decrypt(&first).unwrap(), vec![1]);
    assert!(b.decrypt(&first).unwrap_err().is_decrypt());
    assert_eq!(b.decrypt(&second).unwrap(), vec![2]);
    assert!(b.decrypt(&[0; 4]).unwrap_err().is_decrypt());
}

#[test]
fn rekey_on_both_ends_keeps_the_channel_and_on_one_breaks_it() {
    let (mut a, mut b) = super::support::transports();
    a.rekey_send();
    b.rekey_receive();
    let sealed = a.encrypt(&[7]).unwrap();
    assert_eq!(b.decrypt(&sealed).unwrap(), vec![7]);
    a.rekey_send();
    let unsynced = a.encrypt(&[8]).unwrap();
    assert!(b.decrypt(&unsynced).unwrap_err().is_decrypt());
}

#[test]
fn a_low_order_remote_ephemeral_aborts_the_handshake() {
    let mut responder = handshake(NoisePattern::Xx, false, &key(), None);
    assert_eq!(
        responder.read(&[0; 32]).unwrap_err(),
        RemoteError::handshake("invalid public key")
    );
    let mut one = [0u8; 32];
    one[0] = 1;
    assert_eq!(
        responder.read(&one).unwrap_err(),
        RemoteError::handshake("invalid public key")
    );
    assert!(systemprompt_remote::keys::is_low_order(&[0; 32]));
    assert!(!systemprompt_remote::keys::is_low_order(
        key().public.as_bytes()
    ));
}

#[test]
fn messages_out_of_turn_are_refused() {
    let mut responder = handshake(NoisePattern::Xx, false, &key(), None);
    assert_eq!(
        responder.write(&[]).unwrap_err(),
        RemoteError::handshake("not this side's turn to write")
    );
    let mut initiator = handshake(NoisePattern::Xx, true, &key(), None);
    assert_eq!(
        initiator.read(&[0; 48]).unwrap_err(),
        RemoteError::handshake("not this side's turn to read")
    );
    assert_eq!(
        NoisePattern::Xx.protocol_name(),
        "Noise_XX_25519_ChaChaPoly_SHA256"
    );
    assert_eq!(
        NoisePattern::Ik.protocol_name(),
        "Noise_IK_25519_ChaChaPoly_SHA256"
    );
}
