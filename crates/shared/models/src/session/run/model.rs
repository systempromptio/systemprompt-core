//! A model on offer, as the governing instance describes it, and the wire
//! protocol it is served on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ProviderId;
pub use systemprompt_models::ai::EffortLevel;

/// The wire protocol a model is served on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Messages,
    ChatCompletions,
}

/// What a model accepts beyond plain text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Supports {
    #[serde(default)]
    pub images: bool,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub tool_calls: bool,
    #[serde(default)]
    pub caching: bool,
}

/// A model on offer, as the governing instance describes it. Token counts of 0
/// mean unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    #[serde(default)]
    pub context_window: u32,
    #[serde(default)]
    pub max_output: u32,
    #[serde(default)]
    pub supports: Supports,
    // Why: an instance that publishes no price leaves the model unpriced, so a
    // catalogue written before the field existed still reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<ModelCost>,
    // Why: a picker groups models by who serves them; an instance that does
    // not name the provider leaves it unknown, and older payloads still read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<ModelProvider>,
    // Why: the reasoning effort levels the model's card lists, in the order an
    // effort chip offers them; empty leaves the provider's default only, and a
    // catalogue written before the field existed still reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effort: Vec<EffortLevel>,
}

/// The provider that serves a model: its catalog id, and the display name the
/// instance gives it when it gives one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelProvider {
    pub id: ProviderId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What a model costs, in microdollars per million tokens of each kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCost {
    pub input: i64,
    pub output: i64,
    #[serde(default)]
    pub cache_read: i64,
    #[serde(default)]
    pub cache_write: i64,
}
