//! Unit tests for systemprompt-traits crate.
//!
//! Test structure mirrors the source file structure:
//! - Source: `crates/shared/traits/src/auth.rs`
//! - Test: `crates/tests/unit/shared/traits/src/auth.rs`

#[cfg(test)]
mod approval_default;

#[cfg(test)]
mod auth;

#[cfg(test)]
mod backoff;

#[cfg(test)]
mod cache_epoch;

#[cfg(test)]
mod config_watch;

#[cfg(test)]
mod db_value;

#[cfg(test)]
mod extension_error;

#[cfg(test)]
mod validation;

#[cfg(test)]
mod startup_events;

#[cfg(test)]
mod analytics;

#[cfg(test)]
mod background_tasks;

#[cfg(test)]
mod storage;

#[cfg(test)]
mod context_errors;
#[cfg(test)]
mod context_with_stats;

#[cfg(test)]
mod registry_errors;

#[cfg(test)]
mod content_filter;

#[cfg(test)]
mod ai_providers;

#[cfg(test)]
mod request_status;

#[cfg(test)]
mod agent_run_launcher;

#[cfg(test)]
mod sso_policy;

#[cfg(test)]
mod sso_reason_codes;

#[cfg(test)]
mod secret_pattern;
