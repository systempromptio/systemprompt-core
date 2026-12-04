//! The phone's handshakes: a first pairing over XX, a reconnect over IK.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::{MalformedPart, RemoteError, RemoteResult};
use crate::frame::FrameKind;
use crate::ids::RemoteSessionId;
use crate::keys::{KeyPair, PublicKey};
use crate::noise::{HandshakeOptions, NoiseHandshake, NoisePattern, Transport};
use crate::pairing::Pairing;
use crate::protocol::RemoteProtocol;

use super::payloads::{
    Hello, PatternByte, Proof, Refusal, ResumeRequest, SUPPORTED_VERSIONS, Welcome, decode_json,
    encode_json, join_versions, supported, with_pattern,
};
use super::state::{Session, SessionOptions};
use super::wire::{Wire, closed};

/// What a phone's first pairing starts from.
#[derive(Debug, Clone)]
pub struct PairInput<'a> {
    pub protocol: &'a RemoteProtocol,
    pub static_key: &'a KeyPair,
    pub pairing: &'a Pairing,
    pub now: u64,
    pub options: SessionOptions,
    pub versions: Option<Vec<u32>>,
}

/// What a phone's reconnect starts from; `resume` asks to continue that
/// session.
#[derive(Debug, Clone)]
pub struct ReconnectInput<'a> {
    pub protocol: &'a RemoteProtocol,
    pub static_key: &'a KeyPair,
    pub desktop_key: PublicKey,
    pub resume: Option<ResumeRequest>,
    pub versions: Option<Vec<u32>>,
}

/// A handshake that authenticated and waits to be attached to its session.
#[derive(Debug)]
pub struct Established {
    pub session_id: RemoteSessionId,
    pub remote_static: PublicKey,
    pub transport: Transport,
    pub peer_received: u32,
    pub confirm: bool,
    pub resumed: bool,
}

impl Established {
    pub fn new_session(&self, options: SessionOptions) -> Session {
        Session::new(self.session_id.clone(), self.remote_static, options)
    }

    // Why: attach where no other writer can seal a frame in between; the result is
    // what to resend, in order.
    pub fn attach(self, session: &mut Session, now: u64) -> RemoteResult<Vec<Vec<u8>>> {
        session.attach(self.transport, self.peer_received, now, self.confirm)
    }
}

/// The session id, version and peer's `received` of an accepting welcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcomed {
    pub version: u32,
    pub session: RemoteSessionId,
    pub received: u32,
}

pub fn welcomed(welcome: Welcome) -> RemoteResult<Welcomed> {
    match welcome {
        Welcome::Refused {
            refused: Refusal::Device,
            ..
        } => Err(RemoteError::KeyMismatch {
            expected: None,
            found: "this device".to_owned(),
        }),
        Welcome::Refused {
            refused: Refusal::Version,
            versions,
        } => Err(RemoteError::Incompatible {
            supported: supported(),
            found: join_versions(&versions),
        }),
        Welcome::Accepted { version, .. } if !SUPPORTED_VERSIONS.contains(&version) => {
            Err(RemoteError::Incompatible {
                supported: supported(),
                found: version.to_string(),
            })
        },
        Welcome::Accepted {
            version,
            session,
            received,
        } => Ok(Welcomed {
            version,
            session,
            received,
        }),
    }
}

fn hello(versions: Option<Vec<u32>>, resume: Option<ResumeRequest>) -> Vec<u8> {
    encode_json(&Hello {
        versions: versions.unwrap_or_else(|| SUPPORTED_VERSIONS.to_vec()),
        resume,
    })
}

// Why: refuses a desktop whose key is not the QR's, proves the token inside the
// third message, then waits for the verdict.
pub async fn pair<W: Wire>(wire: &mut W, input: PairInput<'_>) -> RemoteResult<Session> {
    let mut handshake = NoiseHandshake::new(&HandshakeOptions {
        pattern: NoisePattern::Xx,
        initiator: true,
        prologue: &input.protocol.prologue,
        static_key: input.static_key,
        remote_static: None,
        ephemeral: None,
    })?;
    let first = handshake.write(&hello(input.versions, None))?;
    wire.send(with_pattern(PatternByte::Xx, &first)).await?;
    let answer = wire.receive().await?;
    let welcome: Welcome = decode_json(&handshake.read(&answer)?, MalformedPart::Welcome)?;
    let desktop = handshake
        .remote_static()
        .ok_or_else(|| RemoteError::handshake("the desktop sent no static key"))?;
    if desktop != input.pairing.desktop_key {
        return Err(RemoteError::KeyMismatch {
            expected: Some(input.pairing.desktop_key.fingerprint()),
            found: desktop.fingerprint(),
        });
    }
    let accepted = welcomed(welcome)?;
    let proof = encode_json(&Proof {
        token: input.pairing.token.to_base64url(),
    });
    wire.send(handshake.write(&proof)?).await?;
    let mut session = Session::new(accepted.session, desktop, input.options);
    session.attach(handshake.split()?, 0, input.now, false)?;
    let verdict = session.receive(&wire.receive().await?)?;
    match verdict {
        Some(frame) if frame.kind == FrameKind::Close => Err(closed(&frame.payload)),
        Some(frame) if frame.kind == FrameKind::Ack => Ok(session),
        _ => Err(RemoteError::malformed(
            MalformedPart::Handshake,
            "no pairing verdict from the desktop",
        )),
    }
}

// Why: Noise IK to the pinned desktop key; the caller attaches with the
// confirming ack first.
pub async fn reconnect<W: Wire>(
    wire: &mut W,
    input: ReconnectInput<'_>,
) -> RemoteResult<Established> {
    let mut handshake = NoiseHandshake::new(&HandshakeOptions {
        pattern: NoisePattern::Ik,
        initiator: true,
        prologue: &input.protocol.prologue,
        static_key: input.static_key,
        remote_static: Some(input.desktop_key),
        ephemeral: None,
    })?;
    let resume = input.resume;
    let first = handshake.write(&hello(input.versions, resume.clone()))?;
    wire.send(with_pattern(PatternByte::Ik, &first)).await?;
    let answer = wire.receive().await?;
    let accepted = welcomed(decode_json(
        &handshake.read(&answer)?,
        MalformedPart::Welcome,
    )?)?;
    let transport = handshake.split()?;
    if resume
        .as_ref()
        .is_some_and(|resume| resume.session != accepted.session)
    {
        return Err(RemoteError::resume_failed(
            "the desktop no longer holds the session",
        ));
    }
    Ok(Established {
        session_id: accepted.session,
        remote_static: input.desktop_key,
        transport,
        peer_received: if resume.is_some() {
            accepted.received
        } else {
            0
        },
        confirm: true,
        resumed: resume.is_some(),
    })
}
