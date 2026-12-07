//! The usage reads of `/api/v1/brain/stats`.
//!
//! How many facts recall gave and held back over a window of days, the share
//! of given facts a response cited or a person corrected, one row per group
//! (day, topic, kind, principal or agent) and the held-back totals by reason.
//! Re-exported from [`super::views`], where the other read views are.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::views::WithheldCount;

/// What the rows of a stats read are grouped by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatsBy {
    #[default]
    Day,
    Topic,
    Kind,
    Principal,
    Agent,
}

impl StatsBy {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Topic => "topic",
            Self::Kind => "kind",
            Self::Principal => "principal",
            Self::Agent => "agent",
        }
    }

    #[must_use]
    pub const fn groups_facts(self) -> bool {
        matches!(self, Self::Topic | Self::Kind)
    }
}

/// One group's counts: facts given, held back, cited and corrected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsRow {
    pub key: String,
    pub label: String,
    pub given: i64,
    pub held: i64,
    pub cited: i64,
    pub corrected: i64,
}

/// The stats over a window: totals, rates over the given facts, the rows
/// and the held-back totals by reason.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BrainStats {
    pub given: i64,
    pub held: i64,
    pub cited_rate: f64,
    pub corrected_rate: f64,
    pub rows: Vec<StatsRow>,
    pub withheld: Vec<WithheldCount>,
}

#[must_use]
pub fn share(part: i64, whole: i64) -> f64 {
    if whole <= 0 {
        return 0.0;
    }
    let part = u32::try_from(part.clamp(0, whole)).unwrap_or(u32::MAX);
    let whole = u32::try_from(whole).unwrap_or(u32::MAX);
    f64::from(part) / f64::from(whole)
}
