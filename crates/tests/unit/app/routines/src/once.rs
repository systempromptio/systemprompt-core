//! The time of a one-time routine, ported from the desktop app's chat tests.

use chrono::{TimeZone, Utc};
use systemprompt_routines::clock::parse_once;

use crate::fixtures::utc;

fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32, milli: i64) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, second)
        .single()
        .map_or(0, |found| found.timestamp_millis() + milli)
}

#[test]
fn an_iso_time_with_its_offset() {
    let now = utc(2026, 11, 29, 10, 0);
    assert_eq!(
        parse_once("2026-12-01T09:00:00+01:00", "Europe/Madrid", now),
        Some(utc(2026, 12, 1, 8, 0))
    );
    assert_eq!(
        parse_once("2026-12-01T09:00Z", "Europe/Madrid", now),
        Some(utc(2026, 12, 1, 9, 0))
    );
    assert_eq!(
        parse_once("2026-12-01 09:00-0500", "Europe/Madrid", now),
        Some(utc(2026, 12, 1, 14, 0))
    );
    assert_eq!(
        parse_once("2026-12-01T09:00:30.250Z", "Europe/Madrid", now),
        Some(at(2026, 12, 1, 9, 0, 30, 250))
    );
}

#[test]
fn a_wall_clock_time_in_the_zone() {
    let now = utc(2026, 11, 29, 10, 0);
    assert_eq!(
        parse_once("2026-12-01 09:00", "Europe/Madrid", now),
        Some(utc(2026, 12, 1, 8, 0))
    );
    assert_eq!(
        parse_once("2026-07-01T09:00", "Europe/Madrid", now),
        Some(utc(2026, 7, 1, 7, 0))
    );
    assert_eq!(
        parse_once("2026-07-01 09:00:15", "America/New_York", now),
        Some(at(2026, 7, 1, 13, 0, 15, 0))
    );
    assert_eq!(
        parse_once("2026-12-01 09:00", "UTC", now),
        Some(utc(2026, 12, 1, 9, 0))
    );
}

#[test]
fn a_span_from_now() {
    let now = utc(2026, 11, 29, 10, 0);
    assert_eq!(
        parse_once("in 10 minutes", "Europe/Madrid", now),
        Some(now + 600_000)
    );
    assert_eq!(
        parse_once("In 1 minute", "Europe/Madrid", now),
        Some(now + 60_000)
    );
    assert_eq!(
        parse_once("in 2 hours", "Europe/Madrid", now),
        Some(now + 7_200_000)
    );
    assert_eq!(
        parse_once("in 1.5h", "Europe/Madrid", now),
        Some(now + 5_400_000)
    );
    assert_eq!(
        parse_once("in 3 days", "Europe/Madrid", now),
        Some(now + 259_200_000)
    );
    assert_eq!(
        parse_once("  in 45 mins  ", "Europe/Madrid", now),
        Some(now + 2_700_000)
    );
}

#[test]
fn a_time_that_cannot_be_read_is_not_guessed() {
    let now = utc(2026, 11, 29, 10, 0);
    let unreadable = [
        "",
        "tomorrow at 9",
        "in a while",
        "in 10 parsecs",
        "2026-12-01",
        "09:00",
        "2026-02-30 09:00",
        "2026-02-30T09:00:00+01:00",
        "2026-12-01 25:00",
        "2026-12-01T09:75:00Z",
        "1796000000000",
    ];
    for text in unreadable {
        assert_eq!(parse_once(text, "Europe/Madrid", now), None, "{text}");
    }
    assert_eq!(parse_once("2026-12-01 09:00", "Mars/Olympus", now), None);
}
