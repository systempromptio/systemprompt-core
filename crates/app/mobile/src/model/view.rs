//! What the phone draws of a desktop session: compact, one line per thing.
//!
//! Every type here is a binding record, and serialises with the names the
//! `DynWork` phone model used, so its golden files compare as they are.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Serialize;
use systemprompt_identifiers::engine::SessionId;

use super::view_cards::PairedBlock;

/// How a session stands in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "kebab-case")]
pub enum PairedStatus {
    Working,
    NeedsYou,
    Done,
    Error,
}

/// One session in the list of a paired desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedRow {
    pub id: String,
    #[serde(rename = "parentID", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub title: String,
    pub project: String,
    pub directory: String,
    pub desktop: String,
    pub status: PairedStatus,
    pub updated: i64,
    pub background: u32,
}

/// The prompt a turn starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedPrompt {
    pub id: String,
    pub text: String,
    pub files: u32,
}

/// How a turn stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedTurnStatus {
    Running,
    Done,
    Error,
    Interrupted,
}

/// One prompt and everything that answered it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PairedTurn {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<PairedPrompt>,
    pub blocks: Vec<PairedBlock>,
    pub status: PairedTurnStatus,
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
}

/// What kind of work runs on in the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedBackgroundKind {
    Subagent,
    Shell,
}

/// One piece of background work, shown above the composer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedBackgroundItem {
    pub kind: PairedBackgroundKind,
    pub id: String,
    pub label: String,
    #[serde(rename = "sessionID", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
}

/// The background work of a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedBackground {
    pub items: Vec<PairedBackgroundItem>,
}

/// Cache tokens read and written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedCache {
    pub read: u64,
    pub write: u64,
}

/// A model call's tokens as the provider counted them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedTokens {
    pub input: u64,
    pub output: u64,
    pub reasoning: u64,
    pub cache: PairedCache,
}

/// What the context window holds now: the last step with usage after the
/// last completed compaction.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
pub struct PairedContext {
    pub tokens: PairedTokens,
    pub total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    pub at: i64,
}

/// How many prompts and replies a session holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedCounts {
    pub user: u32,
    pub assistant: u32,
}

/// A session's usage for its info sheet and context gauge.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PairedUsage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub cost: f64,
    pub family_cost: f64,
    pub tokens: PairedTokens,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<PairedContext>,
    pub messages: PairedCounts,
    pub compactions: u32,
    pub created: i64,
    pub updated: i64,
}

/// One session as the phone draws it.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
pub struct PairedSession {
    pub row: PairedRow,
    pub turns: Vec<PairedTurn>,
    pub background: PairedBackground,
    pub needs: Vec<PairedBlock>,
    pub children: Vec<PairedRow>,
    pub info: PairedUsage,
}
