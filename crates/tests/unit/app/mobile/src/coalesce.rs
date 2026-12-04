//! The coalesced watch keeps only the latest undelivered state, asks for one
//! flush per burst, and delivers through one flusher in order until released.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_listener_never_sees_an_older_state_after_a_newer_one() {
    let pending = Arc::new(Coalescer::default());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let flusher = Arc::clone(&pending).flusher(Duration::from_millis(5), move |state: &u32| {
        std::thread::sleep(Duration::from_millis(40));
        recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(*state);
    });

    for state in 1..=20_u32 {
        pending.offer(state);
        tokio::time::sleep(Duration::from_millis(3)).await;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
    drop(flusher);

    let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    assert_eq!(seen.last(), Some(&20));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn releasing_the_flusher_stops_its_deliveries() {
    let pending = Arc::new(Coalescer::default());
    let seen = Arc::new(AtomicU32::new(0));
    let recorded = Arc::clone(&seen);
    let flusher = Arc::clone(&pending).flusher(Duration::from_millis(1), move |state: &u32| {
        recorded.store(*state, Ordering::SeqCst);
    });

    pending.offer(1);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    assert_eq!(flusher.abort_and_join().await, None);
    assert!(pending.offer(2));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    assert_eq!(pending.take(), Some(2));
}
