//! A reasoning effort level a model accepts, by the name its provider takes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One reasoning effort level, named as the provider's wire names it.
///
/// The model card lists the levels a model takes (`low`, `medium`,
/// `high`, `max` and so on); a level this build does not know is carried
/// through unchanged, so a newer provider level reaches the wire as written.
/// `default` names the provider's own default: nothing is sent for it.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct EffortLevel(String);

impl EffortLevel {
    pub const DEFAULT: &'static str = "default";

    #[must_use]
    pub fn provider_default() -> Self {
        Self(Self::DEFAULT.to_owned())
    }

    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into().trim().to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        self.is_blank() || self.0.trim() == Self::DEFAULT
    }
}

impl fmt::Display for EffortLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
