//! Unit tests for the systemprompt-update crate, through its public API.
//!
//! Test structure mirrors the source module structure:
//! - Source: `crates/infra/update/src/download.rs`
//! - Test: `crates/tests/unit/infra/update/src/download_tests.rs`
//!
//! No test installs over a real program or starts an installer: the install
//! tests cover the command an installer is handed, never the hand-over.

#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod feed_tests;
#[cfg(test)]
mod install_tests;
#[cfg(test)]
mod manifest_tests;
#[cfg(test)]
mod phase_tests;
#[cfg(test)]
mod prompt_tests;
#[cfg(test)]
mod rollout_tests;
#[cfg(test)]
mod status_tests;
#[cfg(test)]
mod swap_tests;
#[cfg(test)]
mod target_tests;
