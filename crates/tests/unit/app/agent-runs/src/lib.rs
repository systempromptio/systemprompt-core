//! Unit tests for systemprompt-agent-runs crate
//!
//! Tests cover:
//! - RunEventPayload serde round-trips through the tagged `kind` form
//! - HostKind, RunStatus and ErrorClass text round-trips

#![allow(clippy::all)]

#[cfg(test)]
mod a2a;
#[cfg(test)]
mod a2a_repository;
#[cfg(test)]
mod a2a_updates_extra;
#[cfg(test)]
mod claude_code;
#[cfg(test)]
mod claude_code_prepare;
#[cfg(test)]
mod codex_cli;
#[cfg(test)]
mod codex_cli_outcome;
#[cfg(test)]
mod credentials;
#[cfg(test)]
mod credentials_extra;
#[cfg(test)]
mod event_serde;
#[cfg(test)]
mod execute;
#[cfg(test)]
mod execute_paths;
#[cfg(test)]
mod execute_preflight;
#[cfg(test)]
mod execute_resume;
#[cfg(test)]
mod execute_support;
#[cfg(test)]
mod execute_version;
#[cfg(test)]
mod fencing;
#[cfg(test)]
mod governance;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod lease;
#[cfg(test)]
mod opencode;
#[cfg(test)]
mod opencode_outcome;
#[cfg(test)]
mod outputs;
#[cfg(test)]
mod owned_run;
#[cfg(test)]
mod release_bound;
#[cfg(test)]
mod remote;
#[cfg(all(test, unix))]
mod remote_checkout;
#[cfg(test)]
mod remote_clock;
#[cfg(test)]
mod remote_choice;
#[cfg(test)]
mod remote_sweep;
#[cfg(test)]
mod remote_workspace;
#[cfg(test)]
mod repository;
#[cfg(test)]
mod retention;
#[cfg(test)]
mod run_bearer;
#[cfg(test)]
mod run_interrupts;
#[cfg(test)]
mod runner;
#[cfg(test)]
mod runner_claim;
#[cfg(test)]
mod runner_handler;
#[cfg(test)]
mod runner_hooks;
#[cfg(test)]
mod runner_marks;
#[cfg(test)]
mod schedules_agents;
#[cfg(test)]
mod schedules_cadence;
#[cfg(test)]
mod schedules_notify;
#[cfg(test)]
mod session_title;
#[cfg(test)]
mod sessions_child_records;
#[cfg(test)]
mod sessions_contexts;
#[cfg(test)]
mod sessions_device_steer_keys;
#[cfg(test)]
mod sessions_ingest;
#[cfg(test)]
mod task_link;
#[cfg(test)]
mod text_enums;
#[cfg(test)]
mod tool_policy;
