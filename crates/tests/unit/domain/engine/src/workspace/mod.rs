//! Tests for `systemprompt_engine::workspace`, through its public API.

mod confined_git_tests;
mod diff_tests;
mod filter_tests;
mod format_tests;
mod host_git_gate_tests;
mod isolation_tests;
mod marked_tests;
mod paths_tests;
mod registry_key_tests;
mod revert_tests;
#[cfg(unix)]
mod settle_git_tests;
mod snapshot_tests;
mod support;
mod vcs_index_tests;
mod vcs_tests;
mod watch_tests;
mod workspace_tests;
