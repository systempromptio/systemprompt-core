//! The plaintext of one Noise transport message.
//!
//! A 20-byte big-endian header (version, kind, flags, reserved, stream, seq,
//! ack, payload length), the payload, then zeros up to the next bucket, so the
//! relay sees five ciphertext sizes and nothing finer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_remote_wire::envelope::MAX_MESSAGE;

use crate::bytes::{read_u32, write_u32};
use crate::error::{MalformedPart, RemoteError, RemoteResult};
use crate::noise::TAG_LENGTH;

pub const FRAME_VERSION: u8 = 1;
pub const FRAME_HEADER_LENGTH: usize = 20;
pub const FRAME_MAX_LENGTH: usize = MAX_MESSAGE - TAG_LENGTH;
pub const FRAME_MAX_PAYLOAD: usize = FRAME_MAX_LENGTH - FRAME_HEADER_LENGTH;
pub const FRAME_BUCKETS: [usize; 5] = [256, 1024, 4096, 16384, FRAME_MAX_LENGTH];

/// What a frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FrameKind {
    Open = 1,
    Headers = 2,
    Data = 3,
    Credit = 4,
    Reset = 5,
    Ack = 6,
    Ping = 7,
    Pong = 8,
    Close = 9,
}

impl FrameKind {
    pub const ALL: [Self; 9] = [
        Self::Open,
        Self::Headers,
        Self::Data,
        Self::Credit,
        Self::Reset,
        Self::Ack,
        Self::Ping,
        Self::Pong,
        Self::Close,
    ];

    pub fn from_byte(byte: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| *kind as u8 == byte)
    }

    // Why: kinds outside the sequence are never retransmitted on resume.
    pub const fn is_unsequenced(self) -> bool {
        matches!(self, Self::Ack | Self::Ping | Self::Pong)
    }

    // Why: frames that keep the channel moving never wait for room in the replay
    // window.
    pub const fn is_control(self) -> bool {
        self.is_unsequenced() || matches!(self, Self::Credit | Self::Reset | Self::Close)
    }
}

/// The flag bits of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FrameFlags(u8);

impl FrameFlags {
    pub const NONE: Self = Self(0);
    pub const FIN: Self = Self(0x01);
    pub const TEXT: Self = Self(0x02);
    pub const MORE: Self = Self(0x04);
    pub const REKEY: Self = Self(0x80);
    pub const KNOWN: u8 = 0x01 | 0x02 | 0x04 | 0x80;

    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// One decoded frame, every header field kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub flags: FrameFlags,
    pub stream: u32,
    pub seq: u32,
    pub ack: u32,
    pub payload: Vec<u8>,
}

/// A frame before the session numbers and acknowledges it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub kind: FrameKind,
    pub stream: u32,
    pub flags: FrameFlags,
    pub payload: Vec<u8>,
}

impl Outgoing {
    pub const fn new(kind: FrameKind, stream: u32, flags: FrameFlags, payload: Vec<u8>) -> Self {
        Self {
            kind,
            stream,
            flags,
            payload,
        }
    }

    pub const fn session(kind: FrameKind, payload: Vec<u8>) -> Self {
        Self::new(kind, 0, FrameFlags::NONE, payload)
    }
}

pub fn bucket(length: usize) -> usize {
    FRAME_BUCKETS
        .into_iter()
        .find(|size| *size >= length)
        .unwrap_or(FRAME_MAX_LENGTH)
}

impl Frame {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = vec![0u8; bucket(FRAME_HEADER_LENGTH + self.payload.len())];
        bytes[0] = FRAME_VERSION;
        bytes[1] = self.kind as u8;
        bytes[2] = self.flags.bits();
        write_u32(&mut bytes, 4, self.stream);
        write_u32(&mut bytes, 8, self.seq);
        write_u32(&mut bytes, 12, self.ack);
        write_u32(&mut bytes, 16, self.payload.len() as u32);
        let end = (FRAME_HEADER_LENGTH + self.payload.len()).min(bytes.len());
        bytes[FRAME_HEADER_LENGTH..end].copy_from_slice(&self.payload[..end - FRAME_HEADER_LENGTH]);
        bytes
    }

    // Why: strict, one frame has exactly one encoding, so anything else is refused
    // rather than guessed at.
    pub fn decode(bytes: &[u8]) -> RemoteResult<Self> {
        let malformed = |message: String| RemoteError::malformed(MalformedPart::Frame, message);
        if !FRAME_BUCKETS.contains(&bytes.len()) {
            return Err(malformed("size is not a padding bucket".to_owned()));
        }
        if bytes[0] != FRAME_VERSION {
            return Err(malformed(format!("unknown frame version {}", bytes[0])));
        }
        let kind = FrameKind::from_byte(bytes[1])
            .ok_or_else(|| malformed(format!("unknown kind {}", bytes[1])))?;
        if bytes[2] & !FrameFlags::KNOWN != 0 {
            return Err(malformed("unknown flags".to_owned()));
        }
        if bytes[3] != 0 {
            return Err(malformed("reserved byte is set".to_owned()));
        }
        let word = |at: usize| read_u32(bytes, at).unwrap_or_default();
        let length = word(16) as usize;
        if length > bytes.len() - FRAME_HEADER_LENGTH {
            return Err(malformed("payload longer than the frame".to_owned()));
        }
        if bucket(FRAME_HEADER_LENGTH + length) != bytes.len() {
            return Err(malformed("padded past its bucket".to_owned()));
        }
        if bytes[FRAME_HEADER_LENGTH + length..]
            .iter()
            .any(|byte| *byte != 0)
        {
            return Err(malformed("padding is not zero".to_owned()));
        }
        let frame = Self {
            kind,
            flags: FrameFlags::from_bits(bytes[2]),
            stream: word(4),
            seq: word(8),
            ack: word(12),
            payload: bytes[FRAME_HEADER_LENGTH..FRAME_HEADER_LENGTH + length].to_vec(),
        };
        if kind.is_unsequenced() != (frame.seq == 0) {
            return Err(malformed(
                "sequence number does not fit the kind".to_owned(),
            ));
        }
        Ok(frame)
    }
}
