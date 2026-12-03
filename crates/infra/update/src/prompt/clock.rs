//! The wall clock the update prompt reads, and the policy that spaces it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

const DAY_SECS: i64 = 86_400;
const HOUR_SECS: i64 = 3_600;
const LATER_SECS: u64 = 4 * 3_600;
const REQUIRED_COUNTDOWN_SECS: u64 = 60;
const TONIGHT_HOUR: u8 = 2;

/// A moment on the wall clock, in whole seconds since the Unix epoch.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct UpdateInstant(pub u64);

impl UpdateInstant {
    #[must_use]
    pub const fn after(self, secs: u64) -> Self {
        Self(self.0.saturating_add(secs))
    }

    #[must_use]
    pub const fn until(self, later: Self) -> u64 {
        later.0.saturating_sub(self.0)
    }
}

/// How long the update prompt waits between asks, and what a quit does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeferralPolicy {
    pub later_secs: u64,
    pub required_countdown_secs: u64,
    pub tonight_hour: u8,
    pub install_on_quit: bool,
}

impl Default for DeferralPolicy {
    fn default() -> Self {
        Self {
            later_secs: LATER_SECS,
            required_countdown_secs: REQUIRED_COUNTDOWN_SECS,
            tonight_hour: TONIGHT_HOUR,
            install_on_quit: true,
        }
    }
}

#[must_use]
pub fn tonight(now: UpdateInstant, utc_offset_secs: i32, hour: u8) -> UpdateInstant {
    let now_secs = i64::try_from(now.0).unwrap_or(i64::MAX);
    let offset = i64::from(utc_offset_secs);
    let local = now_secs.saturating_add(offset);
    let midnight = local - local.rem_euclid(DAY_SECS);
    let mut target = midnight + i64::from(hour.min(23)) * HOUR_SECS;
    if target <= local {
        target += DAY_SECS;
    }
    UpdateInstant(u64::try_from(target - offset).unwrap_or(0))
}
