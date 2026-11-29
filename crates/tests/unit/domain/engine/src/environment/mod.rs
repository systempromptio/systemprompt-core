//! Tests for `systemprompt_engine::environment`, through its public API.

mod availability_tests;
#[cfg(target_os = "linux")]
mod cgroup_leftover;
#[cfg(target_os = "linux")]
mod sandbox_conformance;
mod session_policy_tests;
mod widen_tests;
