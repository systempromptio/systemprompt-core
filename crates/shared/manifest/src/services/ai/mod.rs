//! AI service configuration model.
//!
//! Plain serde data deserialized from profile config. Split into [`config`]
//! (the `AiConfig` aggregate, sampling, MCP, resilience, and history policy)
//! and [`model`] (per-model capabilities, pricing and governance; the
//! per-model limits are `systemprompt_wire::ModelLimits`). [`pricing`] adds the
//! one cost function to `ModelPricing`, and [`price_tier`] its input-size
//! tiers. All types are re-exported here so consumers use
//! `crate::services::ai::*` regardless of the internal split.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod config;
pub mod model;
pub mod price_tier;
pub mod pricing;

pub use config::{AiConfig, HistoryConfig, McpConfig, ResilienceSettings, SamplingConfig};
pub use model::{ModelCapabilities, ModelDefinition, ModelGovernance, ModelPricing};
pub use price_tier::{MAX_PRICE_TIERS, PriceTier, PriceTierError, PriceTiers};
