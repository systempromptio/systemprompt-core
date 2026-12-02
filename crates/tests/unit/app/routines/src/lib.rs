//! Unit tests for the systemprompt-routines crate.
//!
//! Ported from the desktop app's routines tests: the contract fixtures
//! round-trip, the cron reading, the clock's plan and its daylight-saving
//! cases, one-time times, the sync store and the credential rules.

#[cfg(test)]
mod chats_tests;
#[cfg(test)]
mod clock_dst;
#[cfg(test)]
mod clock_plan;
#[cfg(test)]
mod clock_tick;
#[cfg(test)]
mod credentials;
#[cfg(test)]
mod cron;
#[cfg(test)]
mod fake_governance;
#[cfg(test)]
mod farm_credentials;
#[cfg(test)]
mod farm_tests;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod model_roundtrip;
#[cfg(test)]
mod once;
#[cfg(test)]
mod plans_tests;
#[cfg(test)]
mod proposals_answers;
#[cfg(test)]
mod proposals_tests;
#[cfg(test)]
mod store_edits;
#[cfg(test)]
mod store_file;
#[cfg(test)]
mod store_runs;
#[cfg(test)]
mod sync;
#[cfg(test)]
mod sync_conflict;
#[cfg(test)]
mod sync_exchange;
