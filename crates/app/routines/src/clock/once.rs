//! The time a one-time routine runs at, read from the words a chat passes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::str::FromStr;

use chrono::{FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use chrono_tz::Tz;

use super::cron::local_instant;
use super::{HOUR, MINUTE};

const DAY: i64 = 24 * HOUR;

pub fn parse_once(text: &str, zone: &str, now: i64) -> Option<i64> {
    let value = text.trim();
    if value.len() > 3 && value[..3].eq_ignore_ascii_case("in ") {
        return span(&value[3..], now);
    }
    let (naive, suffix) = moment(value)?;
    match suffix {
        Suffix::Offset(offset) => offset
            .from_local_datetime(&naive)
            .single()
            .map(|at| at.timestamp_millis()),
        Suffix::Wall => wall(&naive, zone),
    }
}

fn span(rest: &str, now: i64) -> Option<i64> {
    let rest = rest.trim();
    let split = rest
        .find(|letter: char| !(letter.is_ascii_digit() || letter == '.'))
        .unwrap_or(rest.len());
    let (number, unit) = rest.split_at(split);
    if number.is_empty() || number.starts_with('.') || number.ends_with('.') {
        return None;
    }
    let amount: f64 = number.parse().ok()?;
    let unit = unit.trim().to_ascii_lowercase();
    let size = match unit.as_str() {
        "m" | "min" | "mins" | "minute" | "minutes" => MINUTE,
        "h" | "hr" | "hrs" | "hour" | "hours" => HOUR,
        "d" | "day" | "days" => DAY,
        _ => return None,
    };
    Some(now + (amount * size as f64).round() as i64)
}

fn digits(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

#[derive(Clone, Copy)]
enum Suffix {
    Wall,
    Offset(FixedOffset),
}

fn moment(value: &str) -> Option<(NaiveDateTime, Suffix)> {
    let (date, rest) = (value.get(..10)?, value.get(10..)?);
    let separator = rest.chars().next()?;
    if !matches!(separator, 'T' | 't' | ' ') {
        return None;
    }
    let mut fields = date.split('-');
    let day = NaiveDate::from_ymd_opt(
        digits(fields.next()?)? as i32,
        digits(fields.next()?)?,
        digits(fields.next()?)?,
    )?;
    let rest = &rest[1..];
    let zone_at = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, suffix) = rest.split_at(zone_at);
    let suffix = offset(suffix)?;
    let time = clock_time(clock, matches!(suffix, Suffix::Offset(_)))?;
    Some((day.and_time(time), suffix))
}

fn clock_time(clock: &str, fraction_allowed: bool) -> Option<NaiveTime> {
    let (whole, fraction) = clock
        .split_once('.')
        .map_or((clock, None), |(a, b)| (a, Some(b)));
    if fraction.is_some() && !fraction_allowed {
        return None;
    }
    let parts: Vec<&str> = whole.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|part| part.len() != 2) {
        return None;
    }
    let second = parts.get(2).map_or(Some(0), |part| digits(part))?;
    let milli = match fraction {
        None => 0,
        Some(text) if parts.len() == 3 => {
            let head: String = text.chars().chain("000".chars()).take(3).collect();
            digits(text)?;
            digits(&head)?
        },
        Some(_) => return None,
    };
    NaiveTime::from_hms_milli_opt(digits(parts[0])?, digits(parts[1])?, second, milli)
}

fn offset(suffix: &str) -> Option<Suffix> {
    if suffix.is_empty() {
        return Some(Suffix::Wall);
    }
    if suffix.eq_ignore_ascii_case("z") {
        return FixedOffset::east_opt(0).map(Suffix::Offset);
    }
    let sign = if suffix.starts_with('-') { -1 } else { 1 };
    let body = suffix[1..].replace(':', "");
    if body.len() != 4 {
        return None;
    }
    let hours = digits(&body[..2])? as i32;
    let minutes = digits(&body[2..])? as i32;
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60)).map(Suffix::Offset)
}

fn wall(naive: &NaiveDateTime, zone: &str) -> Option<i64> {
    local_instant(Tz::from_str(zone).ok()?, naive)
}
