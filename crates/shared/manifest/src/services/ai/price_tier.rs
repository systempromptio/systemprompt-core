//! Input-size price tiers of one model.
//!
//! A [`PriceTier`] names an input-token threshold and the rates that apply to
//! a whole request whose input exceeds it, the way providers price long
//! context. [`PriceTiers`] is the validated, ordered set a
//! [`ModelPricing`](super::ModelPricing) carries: thresholds strictly
//! increasing, every rate non-negative, at most [`MAX_PRICE_TIERS`] tiers. It
//! is a fixed-capacity value so the pricing stays `Copy`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

pub const MAX_PRICE_TIERS: usize = 2;

/// The rates a request pays once its input exceeds `above_input_tokens`.
///
/// An absent cache rate keeps the base rate of the same field.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PriceTier {
    pub above_input_tokens: u32,

    pub input_per_million: f64,

    pub output_per_million: f64,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_per_million: Option<f64>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_per_million: Option<f64>,
}

impl PriceTier {
    fn rates_are_non_negative(&self) -> bool {
        [
            Some(self.input_per_million),
            Some(self.output_per_million),
            self.cache_read_per_million,
            self.cache_write_per_million,
        ]
        .into_iter()
        .flatten()
        .all(|rate| rate >= 0.0)
    }

    fn scaled(self, factor: f64) -> Self {
        Self {
            above_input_tokens: self.above_input_tokens,
            input_per_million: self.input_per_million * factor,
            output_per_million: self.output_per_million * factor,
            cache_read_per_million: self.cache_read_per_million.map(|rate| rate * factor),
            cache_write_per_million: self.cache_write_per_million.map(|rate| rate * factor),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PriceTierError {
    #[error("pricing declares {count} tiers; at most {max} are allowed")]
    TooMany { count: usize, max: usize },

    #[error(
        "pricing tier above {threshold} input tokens does not follow the tier above {previous}; \
         thresholds must be strictly increasing"
    )]
    NotIncreasing { previous: u32, threshold: u32 },

    #[error("pricing tier above {threshold} input tokens declares a negative rate")]
    NegativeRate { threshold: u32 },
}

/// The validated tiers of one model's pricing, lowest threshold first.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PriceTiers {
    tiers: [Option<PriceTier>; MAX_PRICE_TIERS],
}

impl PriceTiers {
    pub const NONE: Self = Self {
        tiers: [None; MAX_PRICE_TIERS],
    };

    pub fn new(tiers: &[PriceTier]) -> Result<Self, PriceTierError> {
        if tiers.len() > MAX_PRICE_TIERS {
            return Err(PriceTierError::TooMany {
                count: tiers.len(),
                max: MAX_PRICE_TIERS,
            });
        }
        let mut held = Self::NONE;
        let mut previous: Option<u32> = None;
        for (slot, tier) in held.tiers.iter_mut().zip(tiers) {
            if let Some(previous) = previous.filter(|p| tier.above_input_tokens <= *p) {
                return Err(PriceTierError::NotIncreasing {
                    previous,
                    threshold: tier.above_input_tokens,
                });
            }
            if !tier.rates_are_non_negative() {
                return Err(PriceTierError::NegativeRate {
                    threshold: tier.above_input_tokens,
                });
            }
            previous = Some(tier.above_input_tokens);
            *slot = Some(*tier);
        }
        Ok(held)
    }

    pub fn declared(&self) -> impl DoubleEndedIterator<Item = &PriceTier> {
        self.tiers.iter().flatten()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiers.iter().all(Option::is_none)
    }

    #[must_use]
    pub fn for_input(&self, total_input_tokens: u64) -> Option<&PriceTier> {
        self.declared()
            .rev()
            .find(|tier| total_input_tokens > u64::from(tier.above_input_tokens))
    }

    #[must_use]
    pub fn scaled(self, factor: f64) -> Self {
        Self {
            tiers: self.tiers.map(|tier| tier.map(|tier| tier.scaled(factor))),
        }
    }
}

impl Serialize for PriceTiers {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.declared())
    }
}

impl<'de> Deserialize<'de> for PriceTiers {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tiers = Vec::<PriceTier>::deserialize(deserializer)?;
        Self::new(&tiers).map_err(serde::de::Error::custom)
    }
}
