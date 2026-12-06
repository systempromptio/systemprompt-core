//! [`Cadence`]: a schedule's cron expression, parsed, and the instant it
//! next fires at.
//!
//! The expression is read as core's scheduler reads a job's, except that the
//! seconds field may be left out: a five-field expression (minute, hour, day,
//! month, weekday) fires at second zero. It matches wall-clock times in the
//! cadence's IANA time zone, UTC unless [`Cadence::in_zone`] names another,
//! so a daily 09:00 stays at 09:00 local time across a daylight-saving change.
//! The instant answered is always strictly after the instant asked: asked
//! from inside a repeated autumn hour, croner can answer that night's first
//! pass, already gone, so the search is asked again from each such answer, at
//! most four times, and fails rather than answer a past time.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use croner::Cron;
use croner::errors::CronError;
use croner::parser::{CronParser, Seconds};

const REPEATED_SEARCHES: usize = 4;

/// A parsed cron cadence and the zone its wall-clock times are read in.
#[derive(Debug, Clone)]
pub struct Cadence {
    cron: Cron,
    zone: Tz,
}

impl Cadence {
    pub fn parse(expression: &str) -> Result<Self, CronError> {
        CronParser::builder()
            .seconds(Seconds::Optional)
            .dom_and_dow(true)
            .build()
            .parse(expression)
            .map(|cron| Self {
                cron,
                zone: Tz::UTC,
            })
    }

    #[must_use]
    pub fn in_zone(self, zone: Tz) -> Self {
        Self { zone, ..self }
    }

    pub fn next_after(&self, instant: DateTime<Utc>) -> Result<DateTime<Utc>, CronError> {
        let mut from = instant;
        for _ in 0..REPEATED_SEARCHES {
            let next = self
                .cron
                .find_next_occurrence(&from.with_timezone(&self.zone), false)?
                .with_timezone(&Utc);
            if next > instant {
                return Ok(next);
            }
            from = next;
        }
        Err(CronError::TimeSearchLimitExceeded)
    }
}
