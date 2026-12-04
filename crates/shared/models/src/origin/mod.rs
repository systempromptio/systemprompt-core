//! Where a persisted AI request came from: the client that produced it, the
//! inbound wire protocol it spoke, and how strongly the client is evidenced.
//!
//! The wire protocol and attestation are closed enums and the client kind is
//! a closed set plus host ids, so `ai_requests.client_kind`,
//! `ai_requests.wire_protocol` and `ai_requests.client_attestation` are
//! CHECK-constrained columns, never free text. This module is the normative
//! specification of client attribution; the hosted gateway documentation
//! restates it for operators.
//!
//! # Evidence tiers
//!
//! [`classify`] answers "which client sent this request?" by walking a ladder
//! of evidence, strongest first. The winning tier sets `client_kind` and
//! `client_attestation`; everything the wire carried is kept in
//! [`ClientEvidence`] so a classification can be audited or corrected later.
//!
//! | tier | header / signal | trust |
//! |------|-----------------|-------|
//! | `host-token` | bridge principal with `x-systemprompt-client-attestation: host-token`; the bridge verified a per-host HMAC token on its loopback and stamped `x-systemprompt-client` itself | cryptographic on the device, channel-bound to the bridge |
//! | `bridge-secret` | bridge principal with `x-systemprompt-client-attestation: bridge-secret`; the caller presented the raw loopback secret, so the host is taken from the lower tiers | channel verified, host not |
//! | `declared` | `x-systemprompt-client: <kind>` from any principal (or passed through on the secret path) | client-asserted, closed vocabulary |
//! | `native-marker` | a structural marker of one harness in the body ([`NativeMarker`]): Claude Code's billing entrypoint or `metadata.user_id` grammars, Codex turn metadata | structural, unforged in practice |
//! | `user-agent` | the exact first product token of `User-Agent` ([`ua_product`]) | weakest tier kept |
//! | `none` | nothing matched; `client_kind` is `other` | honest fallback |
//!
//! `internal` and `unknown` are never produced from live gateway traffic:
//! `internal` pairs with server-side producers and `unknown` with rows written
//! before attribution existed.
//!
//! A conflict between tiers (a host token naming `opencode` under a
//! `claude-cli` User-Agent) is never rejected: the strongest tier wins and the
//! evidence row records the rest. Three inputs are rejected with `400`
//! instead: an `x-systemprompt-client` value outside the vocabulary, an
//! `x-systemprompt-client-attestation` header from anything but the bridge,
//! and a `host-token` attestation naming a client whose host configures itself
//! ([`ConfigOwner::Host`](crate::bridge::host::ConfigOwner)): the bridge holds
//! no loopback credential for such a host, so it has nothing to have verified.
//!
//! The one wire vocabulary is [`ClientKind::as_str`]. A bridge host
//! ([`HostKind`](crate::bridge::host::HostKind)) names a packaging of a
//! product; the wire cannot tell a desktop app from its CLI, so both
//! packagings map onto one `ClientKind`, and [`ClientKind::hosts`] lists the
//! packagings a wire value may stand for. A host that configures itself is
//! [`ClientKind::Host`] with its host id; it is declarable only when the
//! instance's host catalog names it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod attestation;
mod classify;
mod client_kind;
mod evidence;
mod harness;
mod memory;
mod signals;

pub use attestation::{ClientAttestation, NativeMarker};
pub use classify::{
    ClassificationInput, ClassificationRejection, Classified, StainlessHeaders, classify,
};
pub use client_kind::ClientKind;
pub use evidence::ClientEvidence;
pub use memory::MemoryPreference;
pub use signals::{native_marker, ua_product};

use serde::{Deserialize, Serialize};

/// The protocol a request arrived on. `Internal` pairs with
/// [`ClientKind::Internal`]; `Unknown` pairs with [`ClientKind::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InboundWireProtocol {
    #[serde(rename = "anthropic.messages")]
    AnthropicMessages,
    #[serde(rename = "openai.chat")]
    OpenAiChat,
    #[serde(rename = "openai.responses")]
    OpenAiResponses,
    #[serde(rename = "internal")]
    Internal,
    #[serde(rename = "unknown")]
    Unknown,
}

/// Client, wire protocol and attestation of one request, carried together so
/// a producer cannot record one without the others.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RequestOrigin {
    pub client: ClientKind,
    pub wire: InboundWireProtocol,
    pub attestation: ClientAttestation,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OriginParseError {
    #[error("unknown client kind: {value}")]
    ClientKind { value: String },
    #[error("unknown inbound wire protocol: {value}")]
    WireProtocol { value: String },
    #[error("unknown client attestation: {value}")]
    Attestation { value: String },
    #[error("unknown native marker: {value}")]
    NativeMarker { value: String },
    #[error("client kind {0} is not an evaluator harness")]
    NotAHarness(String),
}

impl InboundWireProtocol {
    pub const ALL: [Self; 5] = [
        Self::AnthropicMessages,
        Self::OpenAiChat,
        Self::OpenAiResponses,
        Self::Internal,
        Self::Unknown,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AnthropicMessages => "anthropic.messages",
            Self::OpenAiChat => "openai.chat",
            Self::OpenAiResponses => "openai.responses",
            Self::Internal => "internal",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> Result<Self, OriginParseError> {
        Self::ALL
            .into_iter()
            .find(|wire| wire.as_str() == value)
            .ok_or_else(|| OriginParseError::WireProtocol {
                value: value.to_owned(),
            })
    }
}

impl RequestOrigin {
    pub const INTERNAL: Self = Self {
        client: ClientKind::Internal,
        wire: InboundWireProtocol::Internal,
        attestation: ClientAttestation::Internal,
    };

    #[must_use]
    pub const fn gateway(
        client: ClientKind,
        wire: InboundWireProtocol,
        attestation: ClientAttestation,
    ) -> Self {
        Self {
            client,
            wire,
            attestation,
        }
    }
}
