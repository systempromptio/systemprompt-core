//! The stream-level wire types and what the multiplexer reports to its host.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::error::RemoteError;
use crate::frame::FrameFlags;

pub const STREAM_WINDOW: u32 = 256 * 1024;
pub const MAX_STREAMS: usize = 256;
pub const MAX_WS_MESSAGE: usize = 16 * 1024 * 1024;

pub type StreamHeaders = IndexMap<String, String>;

/// The JSON payload of an `Open` frame: an HTTP request or a WebSocket upgrade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum OpenRequest {
    Http {
        method: String,
        path: String,
        headers: StreamHeaders,
    },
    Ws {
        path: String,
        headers: StreamHeaders,
        protocols: Vec<String>,
    },
}

/// The JSON payload of a `Headers` frame: a response head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponseHead {
    pub status: u16,
    pub headers: StreamHeaders,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
}

/// One data frame from the peer, and the credit it spent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundChunk {
    pub payload: Vec<u8>,
    pub flags: FrameFlags,
    pub cost: u32,
}

/// What happened on a stream, for the host to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MuxEvent {
    Opened {
        stream: u32,
        request: OpenRequest,
    },
    Head {
        stream: u32,
        head: ResponseHead,
    },
    Data {
        stream: u32,
        chunk: InboundChunk,
    },
    Finished {
        stream: u32,
    },
    Credit {
        stream: u32,
    },
    // Why: `keep_inbound` is a reset after the peer already finished its side; what arrived stays
    // readable.
    Failed {
        stream: u32,
        error: RemoteError,
        keep_inbound: bool,
    },
}

/// A whole WebSocket message, text or binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
}

impl WsMessage {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Binary(bytes) => bytes,
        }
    }

    pub const fn is_text(&self) -> bool {
        matches!(self, Self::Text(_))
    }
}

/// A WebSocket message on its way out, sent fragment by fragment as credit
/// allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundMessage {
    message: WsMessage,
    at: usize,
}

impl OutboundMessage {
    pub const fn new(message: WsMessage) -> Self {
        Self { message, at: 0 }
    }

    pub const fn message(&self) -> &WsMessage {
        &self.message
    }

    pub(crate) const fn at(&self) -> usize {
        self.at
    }

    pub(crate) const fn advance(&mut self, by: usize) {
        self.at += by;
    }
}

// Why: a data frame costs its length and at least 1, so empty frames are never
// free; only the empty final frame is.
pub const fn chunk_cost(length: usize, flags: FrameFlags) -> u32 {
    if length == 0 && flags.contains(FrameFlags::FIN) {
        return 0;
    }
    if length == 0 { 1 } else { length as u32 }
}

/// Reassembles one inbound WebSocket message from its fragments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageAssembler {
    parts: Vec<u8>,
}

impl MessageAssembler {
    // Why: Err is the reset code the host sends: `message-too-large` or `protocol`
    // for text that is not UTF-8.
    pub fn push(&mut self, chunk: &InboundChunk) -> Result<Option<WsMessage>, &'static str> {
        if self.parts.len() + chunk.payload.len() > MAX_WS_MESSAGE {
            self.parts.clear();
            return Err("message-too-large");
        }
        self.parts.extend_from_slice(&chunk.payload);
        if chunk.flags.contains(FrameFlags::MORE) {
            return Ok(None);
        }
        let bytes = std::mem::take(&mut self.parts);
        if !chunk.flags.contains(FrameFlags::TEXT) {
            return Ok(Some(WsMessage::Binary(bytes)));
        }
        String::from_utf8(bytes)
            .map(|text| Some(WsMessage::Text(text)))
            .or(Err("protocol"))
    }
}
