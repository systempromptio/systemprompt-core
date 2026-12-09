//! The usage reads of `/api/v1/brain/stats` and `/api/v1/brain/sources`.
//!
//! How many facts recall gave and held back over a window of days, the share
//! of given facts a response cited or a person corrected, one row per group
//! (day, topic, kind, principal or agent) and the held-back totals by reason;
//! and where facts come from: facts added per week by origin, what waits for
//! review, failed reads, and each source's switch, landing and counts.
//! Re-exported from [`super::views`], where the other read views are.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, NaiveDate, Utc};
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

    #[must_use]
    pub const fn pairs_with(self, then: Self) -> bool {
        matches!(self, Self::Principal | Self::Agent) && then.groups_facts()
    }
}

/// One cell of a two-dimension stats read: a principal or agent (`key`)
/// against a kind or topic (`then_key`), and the facts given, cited and
/// corrected there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsCell {
    pub key: String,
    pub label: String,
    pub then_key: String,
    pub then_label: String,
    pub given: i64,
    pub cited: i64,
    pub corrected: i64,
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

/// The stats over a window: totals, rates over the given facts, the rows,
/// the held-back totals by reason and, when a second dimension was asked
/// for, one cell per pair of groups.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BrainStats {
    pub given: i64,
    pub held: i64,
    pub cited_rate: f64,
    pub corrected_rate: f64,
    pub rows: Vec<StatsRow>,
    pub withheld: Vec<WithheldCount>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<StatsCell>,
}

/// Whether a source's new facts wait for a person or arrive confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceLanding {
    Proposal,
    Confirmed,
}

/// Facts added in one week (starting Monday, UTC), by origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceWeek {
    pub start: NaiveDate,
    pub entered: i64,
    pub document: i64,
    pub feed: i64,
    pub agent: i64,
}

/// One source: its capture switch, how its facts land, facts added and
/// failed reads this week, the confirmed share over the window and the
/// last time it produced a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceView {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub enabled: bool,
    pub lands_as: SourceLanding,
    pub added: i64,
    pub confirmed_rate: f64,
    #[serde(default)]
    pub last_run: Option<DateTime<Utc>>,
    pub failed: i64,
}

/// Where facts come from over a window of weeks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainSources {
    pub added_week: i64,
    pub waiting: i64,
    pub failed: i64,
    pub weeks: Vec<SourceWeek>,
    pub sources: Vec<SourceView>,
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
