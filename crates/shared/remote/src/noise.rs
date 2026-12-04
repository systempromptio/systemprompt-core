//! The Noise channel on `snow`: XX for a first pairing, IK for reconnects.
//!
//! `Noise_XX_25519_ChaChaPoly_SHA256` and `Noise_IK_25519_ChaChaPoly_SHA256`,
//! revision 34, with the prologue the host supplies and the session payloads. A
//! read that fails leaves the handshake as it was (snow restores its
//! checkpoint), and a low-order remote key aborts it, as the TypeScript does.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use snow::Builder;
use snow::params::NoiseParams;
use systemprompt_remote_wire::envelope::MAX_MESSAGE;

use crate::error::{DecryptStage, RemoteError, RemoteResult};
use crate::keys::{KEY_LENGTH, KeyPair, PublicKey, SecretKey, is_low_order};

pub const TAG_LENGTH: usize = 16;

/// The two handshake patterns the channel speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoisePattern {
    Xx,
    Ik,
}

impl NoisePattern {
    pub const fn protocol_name(self) -> &'static str {
        match self {
            Self::Xx => "Noise_XX_25519_ChaChaPoly_SHA256",
            Self::Ik => "Noise_IK_25519_ChaChaPoly_SHA256",
        }
    }

    const fn message_count(self) -> usize {
        match self {
            Self::Xx => 3,
            Self::Ik => 2,
        }
    }

    // Why: whether message `index` opens with an ephemeral key; XX's third message
    // is `s, se` only.
    const fn starts_with_ephemeral(self, index: usize) -> bool {
        !matches!((self, index), (Self::Xx, 2))
    }
}

/// What a handshake is built from.
#[derive(Debug, Clone)]
pub struct HandshakeOptions<'a> {
    pub pattern: NoisePattern,
    pub initiator: bool,
    pub prologue: &'a [u8],
    pub static_key: &'a KeyPair,
    pub remote_static: Option<PublicKey>,
    // Why: a fixed ephemeral key is for the published test vectors only.
    pub ephemeral: Option<&'a SecretKey>,
}

/// One side of a Noise handshake in progress.
pub struct NoiseHandshake {
    state: snow::HandshakeState,
    pattern: NoisePattern,
    initiator: bool,
    index: usize,
}

impl std::fmt::Debug for NoiseHandshake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoiseHandshake")
            .field("pattern", &self.pattern)
            .field("initiator", &self.initiator)
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

fn build(options: &HandshakeOptions<'_>) -> Result<snow::HandshakeState, snow::Error> {
    let params: NoiseParams = options.pattern.protocol_name().parse()?;
    let mut builder = Builder::new(params)
        .local_private_key(options.static_key.secret.as_bytes())?
        .prologue(options.prologue)?;
    if let Some(remote) = options.remote_static.as_ref().filter(|_| options.initiator) {
        builder = builder.remote_public_key(remote.as_bytes())?;
    }
    if let Some(ephemeral) = options.ephemeral {
        builder = builder.fixed_ephemeral_key_for_testing_only(ephemeral.as_bytes());
    }
    if options.initiator {
        builder.build_initiator()
    } else {
        builder.build_responder()
    }
}

impl NoiseHandshake {
    pub fn new(options: &HandshakeOptions<'_>) -> RemoteResult<Self> {
        if options.pattern == NoisePattern::Ik
            && options.initiator
            && options.remote_static.is_none()
        {
            return Err(RemoteError::handshake(
                "IK needs the responder's static key",
            ));
        }
        let state = build(options)
            .ok()
            .ok_or_else(|| RemoteError::handshake("could not build the handshake"))?;
        Ok(Self {
            state,
            pattern: options.pattern,
            initiator: options.initiator,
            index: 0,
        })
    }

    pub const fn pattern(&self) -> NoisePattern {
        self.pattern
    }

    pub const fn is_finished(&self) -> bool {
        self.index >= self.pattern.message_count()
    }

    // Why: true when the next message is this side's to write.
    pub const fn is_writing(&self) -> bool {
        !self.is_finished() && self.index.is_multiple_of(2) == self.initiator
    }

    pub fn remote_static(&self) -> Option<PublicKey> {
        self.state
            .get_remote_static()
            .and_then(PublicKey::from_slice)
    }

    pub fn hash(&self) -> Vec<u8> {
        self.state.get_handshake_hash().to_vec()
    }

    pub fn write(&mut self, payload: &[u8]) -> RemoteResult<Vec<u8>> {
        if !self.is_writing() {
            return Err(RemoteError::handshake("not this side's turn to write"));
        }
        let mut message = vec![0u8; MAX_MESSAGE];
        let length = self
            .state
            .write_message(payload, &mut message)
            .ok()
            .ok_or_else(|| RemoteError::handshake("message too long"))?;
        message.truncate(length);
        self.index += 1;
        Ok(message)
    }

    pub fn read(&mut self, message: &[u8]) -> RemoteResult<Vec<u8>> {
        if self.is_finished() || self.is_writing() {
            return Err(RemoteError::handshake("not this side's turn to read"));
        }
        if message.len() > MAX_MESSAGE {
            return Err(RemoteError::handshake("message too long"));
        }
        if self.pattern.starts_with_ephemeral(self.index) {
            let ephemeral = message
                .get(..KEY_LENGTH)
                .ok_or_else(|| RemoteError::handshake("message too short"))?;
            if is_low_order(ephemeral) {
                return Err(RemoteError::handshake("invalid public key"));
            }
        }
        let mut payload = vec![0u8; message.len()];
        let length =
            self.state
                .read_message(message, &mut payload)
                .map_err(|error| match error {
                    snow::Error::Decrypt => RemoteError::Decrypt {
                        stage: DecryptStage::Handshake,
                    },
                    snow::Error::Dh => RemoteError::handshake("invalid public key"),
                    _ => RemoteError::handshake("message too short"),
                })?;
        payload.truncate(length);
        self.index += 1;
        if self
            .remote_static()
            .is_some_and(|key| is_low_order(key.as_bytes()))
        {
            return Err(RemoteError::handshake("invalid public key"));
        }
        Ok(payload)
    }

    // Why: the initiator sends with the first key of Split(), the responder with
    // the second; snow does that.
    pub fn split(self) -> RemoteResult<Transport> {
        let not_finished = || RemoteError::handshake("handshake not finished");
        if !self.is_finished() {
            return Err(not_finished());
        }
        let remote_static = self.remote_static().ok_or_else(not_finished)?;
        let hash = self.hash();
        let state = self
            .state
            .into_transport_mode()
            .ok()
            .ok_or_else(not_finished)?;
        Ok(Transport {
            state,
            hash,
            remote_static,
        })
    }
}

/// The channel after the handshake: both ciphers, the handshake hash and the
/// peer's key.
pub struct Transport {
    state: snow::TransportState,
    hash: Vec<u8>,
    remote_static: PublicKey,
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transport")
            .field("remote_static", &self.remote_static)
            .finish_non_exhaustive()
    }
}

impl Transport {
    pub fn hash(&self) -> &[u8] {
        &self.hash
    }

    pub const fn remote_static(&self) -> PublicKey {
        self.remote_static
    }

    pub fn sending_nonce(&self) -> u64 {
        self.state.sending_nonce()
    }

    pub fn encrypt(&mut self, plaintext: &[u8]) -> RemoteResult<Vec<u8>> {
        let mut sealed = vec![0u8; plaintext.len() + TAG_LENGTH];
        let length = self
            .state
            .write_message(plaintext, &mut sealed)
            .ok()
            .ok_or_else(|| RemoteError::handshake("nonce exhausted"))?;
        sealed.truncate(length);
        Ok(sealed)
    }

    // Why: the nonce advances only on success, so a forged message does not
    // desynchronise the channel.
    pub fn decrypt(&mut self, ciphertext: &[u8]) -> RemoteResult<Vec<u8>> {
        let decrypt = || RemoteError::Decrypt {
            stage: DecryptStage::Transport,
        };
        if ciphertext.len() < TAG_LENGTH {
            return Err(decrypt());
        }
        let mut plaintext = vec![0u8; ciphertext.len()];
        let length = self
            .state
            .read_message(ciphertext, &mut plaintext)
            .ok()
            .ok_or_else(decrypt)?;
        plaintext.truncate(length);
        Ok(plaintext)
    }

    // Why: REKEY of section 11.3; both ends call it at the same message.
    pub fn rekey_send(&mut self) {
        self.state.rekey_outgoing();
    }

    pub fn rekey_receive(&mut self) {
        self.state.rekey_incoming();
    }
}
