//! The state cell's change callbacks: a callback registered while another
//! task updates the cell sees the states in the order they were set, and a
//! callback that reads or updates the cell on its own thread does not block.

use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use systemprompt_harness::client::core::StateCell;

#[test]
fn a_callback_registered_during_updates_sees_them_in_order() {
    for _ in 0..50 {
        let cell = StateCell::new(0_u64);
        let writer = {
            let cell = cell.clone();
            thread::spawn(move || {
                for value in 1..=200 {
                    cell.set(value);
                }
            })
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let _subscription = cell.on_change(move |state| {
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(*state);
        });
        writer.join().unwrap();
        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    }
}

#[test]
fn a_callback_may_read_and_update_its_own_cell() {
    let cell = StateCell::new(0_u64);
    let inner = cell.clone();
    let _subscription = cell.on_change(move |state| {
        if *state == 1 {
            assert_eq!(inner.get(), 1);
            inner.set(2);
        }
    });

    cell.set(1);

    assert_eq!(cell.get(), 2);
}
