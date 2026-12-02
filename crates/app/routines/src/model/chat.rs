//! The routines chat RPC: requests the chat tools leave for the user to answer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::nullable::Nullable;
use super::{ChatChanges, ChatProposal, ChatRequestId, ChatSessionId};

/// What a routines chat tool asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRequestKind {
    List,
    Running,
    Events,
    Get,
    Propose,
    Update,
    Delete,
    Pause,
    Resume,
    Run,
    Settings,
}

/// The background settings a `settings` request proposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSettings {
    pub background: bool,
    pub before: bool,
}

/// One pending request, also pushed as the `request` event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub id: ChatRequestId,
    pub session: ChatSessionId,
    pub kind: ChatRequestKind,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub proposal: Nullable<ChatProposal>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub routine: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub changes: Nullable<ChatChanges>,
    #[serde(
        default,
        deserialize_with = "super::nullable::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub settings: Nullable<ChatSettings>,
}

/// The answer the window gives a request (`answer` input).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAnswer {
    pub id: ChatRequestId,
    pub text: String,
    pub error: bool,
}

/// Whether an answer was still awaited (`answer` output).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAnswerAccepted {
    pub accepted: bool,
}

/// Every request still waiting (`pending` output).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatPending {
    pub requests: Vec<ChatRequest>,
}

/// A request the chat took back (`withdraw` event).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatWithdraw {
    pub id: ChatRequestId,
}
