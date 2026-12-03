//! The one reading of a routine's five-field cron, in its time zone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Duration, NaiveDateTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;
use croner5::Cron;
use croner5::parser::{CronParser, Seconds, Year};

use crate::RoutinesError;
use crate::model::RoutineSchedule;

/// What keeps a cron from ever running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CronProblem {
    Count,
    Minute,
    Hour,
    Day,
    Month,
    Weekday,
    Never,
}

impl CronProblem {
    pub const ALL: [Self; 7] = [
        Self::Count,
        Self::Minute,
        Self::Hour,
        Self::Day,
        Self::Month,
        Self::Weekday,
        Self::Never,
    ];
    const FIELDS: [Self; 5] = [
        Self::Minute,
        Self::Hour,
        Self::Day,
        Self::Month,
        Self::Weekday,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Month => "month",
            Self::Weekday => "weekday",
            Self::Never => "never",
        }
    }

    pub const fn english(self) -> &'static str {
        match self {
            Self::Count => "A cron has five fields: minute, hour, day, month, weekday.",
            Self::Minute => "The minute must be between 0 and 59.",
            Self::Hour => "The hour must be between 0 and 23.",
            Self::Day => "The day of the month must be between 1 and 31.",
            Self::Month => "The month must be between 1 and 12.",
            Self::Weekday => "The day of the week must be between 0 and 7.",
            Self::Never => "This schedule never runs.",
        }
    }
}

impl fmt::Display for CronProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.english())
    }
}

const SLACK_HOURS: i64 = 3;
const SEARCH: usize = 512;

pub(crate) fn local_instant(zone: Tz, naive: &NaiveDateTime) -> Option<i64> {
    if let Some(at) = zone.from_local_datetime(naive).earliest() {
        return Some(at.timestamp_millis());
    }
    let before = zone
        .from_local_datetime(&(*naive - Duration::hours(1)))
        .earliest()?;
    let shift = i64::from(before.offset().fix().local_minus_utc()) * 1000;
    Some(naive.and_utc().timestamp_millis() - shift)
}

fn parser() -> CronParser {
    CronParser::builder()
        .seconds(Seconds::Disallowed)
        .year(Year::Disallowed)
        .build()
}

pub fn cron_problem(cron: &str) -> Option<CronProblem> {
    let parts: Vec<&str> = cron.split_whitespace().collect();
    if parts.len() != 5 {
        return Some(CronProblem::Count);
    }
    let alone = |index: usize| {
        let pattern: Vec<&str> = (0..5)
            .map(|other| if other == index { parts[other] } else { "*" })
            .collect();
        parser().parse(&pattern.join(" ")).is_err()
    };
    if let Some(field) = (0..5).find(|index| alone(*index)) {
        return Some(CronProblem::FIELDS[field]);
    }
    let Ok(parsed) = parser().parse(&parts.join(" ")) else {
        return Some(CronProblem::Count);
    };
    let epoch = Utc.timestamp_millis_opt(0).single()?;
    parsed
        .find_next_occurrence(&epoch, false)
        .err()
        .map(|_| CronProblem::Never)
}

/// A cron that runs, read in its IANA zone.
#[derive(Debug, Clone)]
pub struct ZonedCron {
    cron: Cron,
    zone: Tz,
}

impl ZonedCron {
    pub fn new(cron: &str, timezone: &str) -> Result<Self, RoutinesError> {
        if let Some(problem) = cron_problem(cron) {
            return Err(RoutinesError::Cron(problem));
        }
        let Ok(zone) = Tz::from_str(timezone) else {
            return Err(RoutinesError::UnknownZone {
                zone: timezone.to_owned(),
            });
        };
        let Ok(cron) = parser().parse(cron.trim()) else {
            return Err(RoutinesError::Cron(CronProblem::Count));
        };
        Ok(Self { cron, zone })
    }

    pub fn from_schedule(schedule: &RoutineSchedule) -> Result<Self, RoutinesError> {
        Self::new(&schedule.cron, &schedule.timezone)
    }

    // Why: the cron matches wall times, mapped to instants by the desktop app's DST
    // rule.
    fn wall(&self, ms: i64) -> Option<DateTime<Utc>> {
        let local = self.zone.timestamp_millis_opt(ms).single()?.naive_local();
        Some(local.and_utc())
    }

    fn instant(&self, wall: &DateTime<Utc>) -> Option<i64> {
        local_instant(self.zone, &wall.naive_utc())
    }

    pub fn next_after(&self, ms: i64) -> Option<i64> {
        let start = self.wall(ms)? - Duration::hours(SLACK_HOURS);
        let mut best: Option<(i64, DateTime<Utc>)> = None;
        for wall in self.cron.iter_after(start).take(SEARCH) {
            if best.is_some_and(|(_, first)| wall > first + Duration::hours(SLACK_HOURS)) {
                break;
            }
            match self.instant(&wall) {
                Some(at) if at > ms && best.is_none_or(|(held, _)| at < held) => {
                    best = Some((at, best.map_or(wall, |(_, first)| first)));
                },
                _ => {},
            }
        }
        best.map(|(at, _)| at)
    }

    pub fn previous_before(&self, ms: i64) -> Option<i64> {
        let start = self.wall(ms)? + Duration::hours(SLACK_HOURS);
        let mut best: Option<(i64, DateTime<Utc>)> = None;
        for wall in self.cron.iter_before(start).take(SEARCH) {
            if best.is_some_and(|(_, first)| wall < first - Duration::hours(SLACK_HOURS)) {
                break;
            }
            match self.instant(&wall) {
                Some(at) if at < ms && best.is_none_or(|(held, _)| at > held) => {
                    best = Some((at, best.map_or(wall, |(_, first)| first)));
                },
                _ => {},
            }
        }
        best.map(|(at, _)| at)
    }
}
