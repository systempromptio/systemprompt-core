//! A schedule's cadence matches wall-clock times in its zone: UTC by
//! default, and a named IANA zone across a daylight-saving change. A daily
//! time that falls in the spring-forward gap fires at the first wall-clock
//! instant after the gap; one in the repeated autumn hour fires once, at its
//! first pass, and next on the following day. The instant answered is
//! always after the instant asked, even from inside the repeated hour.

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use systemprompt_agent_runs::schedules::Cadence;

#[test]
fn a_cadence_with_no_zone_fires_in_utc() {
    let cadence = Cadence::parse("0 9 * * *").unwrap();
    let after = Utc.with_ymd_and_hms(2026, 1, 10, 8, 0, 0).unwrap();
    assert_eq!(
        cadence.next_after(after).unwrap(),
        Utc.with_ymd_and_hms(2026, 1, 10, 9, 0, 0).unwrap()
    );
}

#[test]
fn a_zoned_cadence_keeps_its_local_hour_across_summer_time() {
    let cadence = Cadence::parse("0 9 * * *")
        .unwrap()
        .in_zone(Tz::Europe__London);
    let winter = Utc.with_ymd_and_hms(2026, 1, 10, 8, 0, 0).unwrap();
    let summer = Utc.with_ymd_and_hms(2026, 7, 10, 7, 0, 0).unwrap();
    assert_eq!(
        cadence.next_after(winter).unwrap(),
        Utc.with_ymd_and_hms(2026, 1, 10, 9, 0, 0).unwrap()
    );
    assert_eq!(
        cadence.next_after(summer).unwrap(),
        Utc.with_ymd_and_hms(2026, 7, 10, 8, 0, 0).unwrap()
    );
}

fn nightly_in_london() -> Cadence {
    Cadence::parse("30 1 * * *")
        .unwrap()
        .in_zone(Tz::Europe__London)
}

#[test]
fn a_daily_time_in_the_spring_forward_gap_fires_when_the_gap_ends() {
    let cadence = nightly_in_london();
    let day_before = Utc.with_ymd_and_hms(2026, 3, 28, 12, 0, 0).unwrap();
    let gap_ends = Utc.with_ymd_and_hms(2026, 3, 29, 1, 0, 0).unwrap();
    assert_eq!(cadence.next_after(day_before).unwrap(), gap_ends);
    assert_eq!(
        cadence.next_after(gap_ends).unwrap(),
        Utc.with_ymd_and_hms(2026, 3, 30, 0, 30, 0).unwrap()
    );
}

#[test]
fn a_daily_time_in_the_repeated_autumn_hour_fires_once_at_its_first_pass() {
    let cadence = nightly_in_london();
    let day_before = Utc.with_ymd_and_hms(2026, 10, 24, 12, 0, 0).unwrap();
    let first_pass = Utc.with_ymd_and_hms(2026, 10, 25, 0, 30, 0).unwrap();
    assert_eq!(cadence.next_after(day_before).unwrap(), first_pass);
    assert_eq!(
        cadence.next_after(first_pass).unwrap(),
        Utc.with_ymd_and_hms(2026, 10, 26, 1, 30, 0).unwrap()
    );
}

#[test]
fn a_daily_time_asked_for_inside_the_repeated_hour_answers_the_next_day() {
    let cadence = nightly_in_london();
    let second_hour = Utc.with_ymd_and_hms(2026, 10, 25, 1, 10, 0).unwrap();
    let next = cadence.next_after(second_hour).unwrap();
    assert!(next > second_hour);
    assert_eq!(next, Utc.with_ymd_and_hms(2026, 10, 26, 1, 30, 0).unwrap());
}
