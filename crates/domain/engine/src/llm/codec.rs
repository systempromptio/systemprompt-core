//! The wire protocols a model call is shaped and decoded by, as a registry
//! keyed by [`ModelProtocolId`].
//!
//! A [`ProtocolCodec`] shapes the request body, appends its path to the
//! endpoint's base URL, names the protocol headers it needs and makes a
//! [`StreamDecoder`] for the answer's event stream. [`ProtocolCodecs`] holds
//! the codecs a composition offers: the core ones ([`MessagesCodec`],
//! [`ChatCodec`]) and any an engine extension contributes. A model whose
//! protocol no codec serves fails with `LlmError::UnknownProtocol`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use systemprompt_identifiers::engine::ModelProtocolId;
use url::PathSegmentsMut;

use crate::llm::error::LlmError;
use crate::llm::event::Event;
use crate::llm::model::Request;
use crate::llm::sse::SseFrame;
use crate::llm::{chat, messages};

/// One wire protocol: how a neutral request is shaped for it and how its
/// event stream is read back, held as `dyn ProtocolCodec`.
///
/// `headers` are the protocol's own headers; each is sent only when the
/// endpoint does not set a header of that name itself.
pub trait ProtocolCodec: Send + Sync {
    fn id(&self) -> &ModelProtocolId;

    // JSON: the provider request body before the endpoint's metadata is merged in.
    fn body(&self, request: &Request) -> Value;

    fn path(&self, segments: &mut PathSegmentsMut<'_>);

    fn headers(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn decoder(&self) -> Box<dyn StreamDecoder>;
}

/// Reads one answer's SSE frames into unified events, held as
/// `dyn StreamDecoder` for the life of one stream.
///
/// `push` takes each frame in order, `is_complete` reports that the protocol's
/// own end marker arrived, and `finish` closes the stream once, failing when
/// the answer ended before it finished.
pub trait StreamDecoder: Send {
    fn push(&mut self, frame: &SseFrame) -> Result<Vec<Event>, LlmError>;
    fn finish(&mut self) -> Result<Vec<Event>, LlmError>;
    fn is_complete(&self) -> bool;
}

/// The Anthropic Messages protocol (`POST {base}/messages`).
#[derive(Debug, Clone)]
pub struct MessagesCodec {
    id: ModelProtocolId,
}

impl MessagesCodec {
    pub const ID: &'static str = "messages";
}

impl Default for MessagesCodec {
    fn default() -> Self {
        Self {
            id: ModelProtocolId::new(Self::ID),
        }
    }
}

impl ProtocolCodec for MessagesCodec {
    fn id(&self) -> &ModelProtocolId {
        &self.id
    }

    // JSON: the Messages request body before the endpoint's metadata is merged in.
    fn body(&self, request: &Request) -> Value {
        messages::body(request)
    }

    fn path(&self, segments: &mut PathSegmentsMut<'_>) {
        segments.push("messages");
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![(
            "anthropic-version".to_owned(),
            messages::API_VERSION.to_owned(),
        )]
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(messages::MessagesDecoder::default())
    }
}

/// The `OpenAI` Chat Completions protocol (`POST {base}/chat/completions`).
#[derive(Debug, Clone)]
pub struct ChatCodec {
    id: ModelProtocolId,
}

impl ChatCodec {
    pub const ID: &'static str = "chat_completions";
}

impl Default for ChatCodec {
    fn default() -> Self {
        Self {
            id: ModelProtocolId::new(Self::ID),
        }
    }
}

impl ProtocolCodec for ChatCodec {
    fn id(&self) -> &ModelProtocolId {
        &self.id
    }

    // JSON: the Chat Completions request body before the endpoint's metadata is
    // merged in.
    fn body(&self, request: &Request) -> Value {
        chat::body(request)
    }

    fn path(&self, segments: &mut PathSegmentsMut<'_>) {
        segments.push("chat").push("completions");
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(chat::ChatDecoder::default())
    }
}

/// The codecs a composition offers, one per protocol id.
///
/// [`ProtocolCodecs::core`] holds the two core protocols;
/// [`ProtocolCodecs::with`] adds one more, and a codec whose id is already
/// served is refused, so a contribution never replaces a protocol already on
/// offer.
#[derive(Clone)]
pub struct ProtocolCodecs {
    codecs: Vec<Arc<dyn ProtocolCodec>>,
}

impl ProtocolCodecs {
    pub fn core() -> Self {
        Self {
            codecs: vec![
                Arc::new(MessagesCodec::default()),
                Arc::new(ChatCodec::default()),
            ],
        }
    }

    #[must_use]
    pub fn with(mut self, codec: Arc<dyn ProtocolCodec>) -> Self {
        if self.find(codec.id()).is_some() {
            tracing::warn!(protocol = %codec.id(), "a codec for this protocol is already offered; not added");
        } else {
            self.codecs.push(codec);
        }
        self
    }

    pub fn get(&self, protocol: &ModelProtocolId) -> Result<&dyn ProtocolCodec, LlmError> {
        self.find(protocol)
            .ok_or_else(|| LlmError::UnknownProtocol {
                protocol: protocol.clone(),
            })
    }

    pub fn ids(&self) -> Vec<&ModelProtocolId> {
        self.codecs.iter().map(|codec| codec.id()).collect()
    }

    fn find(&self, protocol: &ModelProtocolId) -> Option<&dyn ProtocolCodec> {
        self.codecs
            .iter()
            .find(|codec| codec.id() == protocol)
            .map(Arc::as_ref)
    }
}

impl fmt::Debug for ProtocolCodecs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.ids()).finish()
    }
}
