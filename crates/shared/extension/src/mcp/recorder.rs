//! The access-audit seam of the generic toolset host.
//!
//! Core decides who may list and call a tool; where the outcome is written is
//! the installation's choice. An extension implements [`McpAccessRecorder`]
//! and contributes a factory with
//! `c.slot::<AccessRecorderSlot>().recorder(..)`
//! ([`AccessRecorderSlot`](super::AccessRecorderSlot)); the kernel
//! builds every contributed recorder once and the host reports each outcome
//! to all of them. A recorder is best-effort by contract: it returns nothing,
//! so an audit write that fails can never fail the call it describes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{McpServerId, UserId};

/// What happened to one request at the host's gate.
///
/// The credential was accepted (`Authenticated`), the tool ran (`Used`), an
/// event stream opened (`Subscribed`, with the event type as `tool`),
/// authentication or the governance chain refused it (`Rejected`), or the
/// caller is authenticated but the tool's declared access excludes it
/// (`Forbidden`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpAccessOutcome<'a> {
    Authenticated,
    Used,
    Subscribed,
    Rejected { reason: &'a str },
    Forbidden { reason: &'a str },
}

impl McpAccessOutcome<'_> {
    #[must_use]
    pub const fn action(&self) -> &'static str {
        match self {
            Self::Authenticated => "authenticated",
            Self::Used => "used",
            Self::Subscribed => "subscribed",
            Self::Rejected { .. } => "rejected",
            Self::Forbidden { .. } => "forbidden",
        }
    }
}

/// One audited outcome.
///
/// `user_id` is absent when no caller was identified; `caller_purpose` names
/// the purpose a credential is bound to (a remote role's
/// `remote-session:<context id>`), absent for the owner's own calls.
#[derive(Debug, Clone, Copy)]
pub struct McpAccessEvent<'a> {
    pub server: &'a McpServerId,
    pub tool: &'a str,
    pub user_id: Option<&'a UserId>,
    pub caller_purpose: Option<&'a str>,
    pub outcome: McpAccessOutcome<'a>,
}

/// Writes host access outcomes somewhere durable.
///
/// `#[async_trait]` because recorders are held as `Arc<dyn …>`.
#[async_trait]
pub trait McpAccessRecorder: Send + Sync + Debug {
    async fn record(&self, event: McpAccessEvent<'_>);
}

pub type SharedMcpAccessRecorder = Arc<dyn McpAccessRecorder>;
