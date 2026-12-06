//! Ids and results shared by the screen model tests.

use systemprompt_identifiers::engine::IdClock;

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// One clock for every id the tests mint, so ids a test compares are ordered.
pub static IDS: IdClock = IdClock::new();
