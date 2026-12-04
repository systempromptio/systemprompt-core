//! The coalesced watch keeps only the latest undelivered state and asks for
//! one flush per burst.

use systemprompt_mobile::{COALESCE, Coalescer};

#[test]
fn the_first_offer_of_a_burst_schedules_one_flush_and_later_ones_replace_it() {
    let pending = Coalescer::default();

    assert!(pending.offer(1));
    assert!(!pending.offer(2));
    assert!(!pending.offer(3));
    assert_eq!(pending.take(), Some(3));
    assert_eq!(pending.take(), None);
    assert!(pending.offer(4));
}

#[test]
fn the_interval_is_about_thirty_a_second() {
    assert!(COALESCE.as_millis() >= 30 && COALESCE.as_millis() <= 40);
}
