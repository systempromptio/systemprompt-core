//! Tests for `systemprompt_engine::environment`, through its public API.

#[cfg(target_os = "linux")]
mod cgroup_leftover;
#[cfg(target_os = "linux")]
mod sandbox_conformance;
mod widen_tests;
