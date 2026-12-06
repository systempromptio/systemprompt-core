//! The desktop's answer to a channel's first message.
//!
//! XX for a pairing, IK for a known device. A pairing it refuses is still told
//! to the phone, over the new channel, before failing. It completes only once
//! the phone is authenticated and live: after the XX third message, or after
//! the phone's first frame on a new IK channel.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use subtle::ConstantTimeEq;

use crate::bytes::from_base64url;
use crate::error::{MalformedPart, PairingRejection, RemoteError, RemoteResult};
use crate::frame::{Frame, FrameFlags, FrameKind, Outgoing};
use crate::ids::RemoteSessionId;
use crate::keys::{KeyPair, PublicKey, random_array};
use crate::noise::{HandshakeOptions, NoiseHandshake, NoisePattern, Transport};
use crate::pairing::{PairingToken, ShownPairing};
use crate::protocol::RemoteProtocol;

use super::handshake::Established;
use super::payloads::{
    Hello, PatternByte, Proof, Refusal, SUPPORTED_VERSIONS, Welcome, decode_json, encode_json,
    join_versions, supported,
};
use super::state::{Session, SessionOptions};
use super::wire::Wire;

/// What the desktop knows when it answers: the protocol it speaks, the pairing
/// shown, used tokens, paired devices and live sessions.
pub trait AcceptPolicy: Sync {
    fn protocol(&self) -> &RemoteProtocol;

    // Why: read again when the proof arrives; it may have been cancelled, replaced
    // or let expire since.
    fn pairing(&self) -> Option<ShownPairing>;
    fn used(&self, token: &PairingToken) -> bool;
    // Why: false when another channel claimed the token first; runs before the
    // verdict is sent.
    fn claim(&self, token: &PairingToken) -> bool;
    fn device(&self, phone: &PublicKey) -> bool;
    // Why: the `received` of the live session with this id, when it belongs to this
    // device.
    fn session(&self, id: &RemoteSessionId, phone: &PublicKey) -> Option<u32>;
    fn now(&self) -> u64;
}

/// What an accepted channel produced.
#[derive(Debug)]
pub enum Accepted {
    Paired { session: Session, phone: PublicKey },
    Reconnected(Established),
}

fn pattern_of(first: &[u8]) -> RemoteResult<NoisePattern> {
    match first.first() {
        Some(byte) if *byte == PatternByte::Xx as u8 => Ok(NoisePattern::Xx),
        Some(byte) if *byte == PatternByte::Ik as u8 => Ok(NoisePattern::Ik),
        _ => Err(RemoteError::malformed(
            MalformedPart::Handshake,
            "unknown pattern",
        )),
    }
}

async fn refuse<W: Wire>(
    wire: &mut W,
    handshake: &mut NoiseHandshake,
    refused: Refusal,
) -> RemoteResult<()> {
    let answer = encode_json(&Welcome::Refused {
        refused,
        versions: SUPPORTED_VERSIONS.to_vec(),
    });
    wire.send(handshake.write(&answer)?).await
}

pub async fn accept<W: Wire, P: AcceptPolicy>(
    wire: &mut W,
    first: &[u8],
    static_key: &KeyPair,
    policy: &P,
    options: SessionOptions,
) -> RemoteResult<Accepted> {
    let pattern = pattern_of(first)?;
    let mut handshake = NoiseHandshake::new(&HandshakeOptions {
        pattern,
        initiator: false,
        prologue: &policy.protocol().prologue,
        static_key,
        remote_static: None,
        ephemeral: None,
    })?;
    let hello: Hello = decode_json(&handshake.read(&first[1..])?, MalformedPart::Hello)?;
    let Some(chosen) = hello
        .versions
        .iter()
        .copied()
        .filter(|v| SUPPORTED_VERSIONS.contains(v))
        .max()
    else {
        refuse(wire, &mut handshake, Refusal::Version).await?;
        return Err(RemoteError::Incompatible {
            supported: supported(),
            found: join_versions(&hello.versions),
        });
    };
    let phone = handshake.remote_static();
    if pattern == NoisePattern::Ik && !phone.as_ref().is_some_and(|key| policy.device(key)) {
        refuse(wire, &mut handshake, Refusal::Device).await?;
        return Err(RemoteError::KeyMismatch {
            expected: None,
            found: phone.map_or_else(|| "none".to_owned(), |key| key.fingerprint()),
        });
    }
    let resume = hello.resume.filter(|_| pattern == NoisePattern::Ik);
    let existing = resume
        .as_ref()
        .zip(phone.as_ref())
        .and_then(|(resume, key)| {
            policy
                .session(&resume.session, key)
                .map(|received| (resume.session.clone(), received, resume.received))
        });
    let id = match &existing {
        Some((id, _, _)) => id.clone(),
        None => RemoteSessionId::from_bytes(&random_array::<16>()?),
    };
    let welcome = Welcome::Accepted {
        version: chosen,
        session: id.clone(),
        received: existing.as_ref().map_or(0, |e| e.1),
    };
    wire.send(handshake.write(&encode_json(&welcome))?).await?;
    match (pattern, phone) {
        (NoisePattern::Ik, Some(phone)) => {
            let mut transport = handshake.split()?;
            authenticated(wire, |message| confirmed(&mut transport, message)).await?;
            Ok(Accepted::Reconnected(Established {
                session_id: id,
                remote_static: phone,
                transport,
                peer_received: existing.as_ref().map_or(0, |e| e.2),
                confirm: false,
                resumed: existing.is_some(),
            }))
        },
        _ => paired(wire, handshake, id, policy, options).await,
    }
}

async fn paired<W: Wire, P: AcceptPolicy>(
    wire: &mut W,
    mut handshake: NoiseHandshake,
    id: RemoteSessionId,
    policy: &P,
    options: SessionOptions,
) -> RemoteResult<Accepted> {
    let proof = authenticated(wire, |message| handshake.read(message)).await?;
    let proof: Proof = decode_json(&proof, MalformedPart::Proof)?;
    let transport = handshake.split()?;
    let phone = transport.remote_static();
    let mut session = Session::new(id, phone, options);
    let now = policy.now();
    session.attach(transport, 0, now, false)?;
    if let Some(reason) = verify(policy, &proof.token, now) {
        let payload = format!("pairing:{reason}").into_bytes();
        if let Some(close) = session.send(Outgoing::session(FrameKind::Close, payload), now)? {
            wire.send(close).await?;
        }
        return Err(RemoteError::PairingRejected { reason });
    }
    if let Some(ack) = session.send(Outgoing::session(FrameKind::Ack, Vec::new()), now)? {
        wire.send(ack).await?;
    }
    Ok(Accepted::Paired { session, phone })
}

// Why: checked against the pairing shown now; claiming is the last step, so
// only a proof that passed everything else uses it up.
fn verify<P: AcceptPolicy>(policy: &P, proof: &str, now: u64) -> Option<PairingRejection> {
    let Some(token) = from_base64url(proof).and_then(|bytes| PairingToken::from_slice(&bytes))
    else {
        return Some(PairingRejection::Token);
    };
    if policy.used(&token) {
        return Some(PairingRejection::Used);
    }
    let Some(shown) = policy.pairing() else {
        return Some(PairingRejection::Cancelled);
    };
    if !bool::from(token.as_bytes().ct_eq(shown.token.as_bytes())) {
        return Some(PairingRejection::Token);
    }
    if now >= shown.expires {
        return Some(PairingRejection::Expired);
    }
    (!policy.claim(&token)).then_some(PairingRejection::Used)
}

// Why: on the desktop's new channel a message that fails to decrypt is the live
// channel's, so it is handed back.
async fn authenticated<W: Wire, T>(
    wire: &mut W,
    mut open: impl FnMut(&[u8]) -> RemoteResult<T> + Send,
) -> RemoteResult<T> {
    loop {
        let message = wire.receive().await?;
        match open(&message) {
            Ok(value) => return Ok(value),
            Err(error) if error.is_decrypt() && wire.rejects() => wire.reject(),
            Err(error) => return Err(error),
        }
    }
}

// Why: the reconnecting phone's first transport frame, an ack, holds the new
// keys, so it is live, not a replay.
fn confirmed(transport: &mut Transport, message: &[u8]) -> RemoteResult<()> {
    let frame = Frame::decode(&transport.decrypt(message)?)?;
    if frame.flags.contains(FrameFlags::REKEY) {
        transport.rekey_receive();
    }
    if frame.kind == FrameKind::Ack {
        Ok(())
    } else {
        Err(RemoteError::malformed(
            MalformedPart::Handshake,
            "no confirmation",
        ))
    }
}
