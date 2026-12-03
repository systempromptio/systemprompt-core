//! [`Cadence`]: a schedule's cron expression, parsed, and the instant it
//! next fires at.
//!
//! The expression is read as core's scheduler reads a job's, in UTC, except
//! that the seconds field may be left out: a five-field expression (minute,
//! hour, day, month, weekday) fires at second zero.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use croner::Cron;
use croner::errors::CronError;
use croner::parser::{CronParser, Seconds};

/// A parsed cron cadence.
#[derive(Debug, Clone)]
pub struct Cadence {
    cron: Cron,
}

impl Cadence {
    pub fn parse(expression: &str) -> Result<Self, CronError> {
        CronParser::builder()
            .seconds(Seconds::Optional)
            .dom_and_dow(true)
            .build()
            .parse(expression)
            .map(|cron| Self { cron })
    }

    pub fn next_after(&self, instant: DateTime<Utc>) -> Result<DateTime<Utc>, CronError> {
        self.cron.find_next_occurrence(&instant, false)
    }
}
