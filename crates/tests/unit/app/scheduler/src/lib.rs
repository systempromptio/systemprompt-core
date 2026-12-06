//! Unit tests for systemprompt-scheduler crate
//!
//! Tests cover:
//! - JobStatus enum serialization and display
//! - SchedulerError construction and formatting
//! - DesiredStatus and ServiceAction state types
//! - VerifiedServiceState action determination logic
//! - ReconciliationResult tracking and success conditions
//! - StartupPlan / RestartPlan pure plan computation
//! - JobExecutionService parameter parsing, selection, and run recording

#![allow(clippy::all)]

#[cfg(all(test, unix))]
mod admin_cli_disconnect;
#[cfg(test)]
mod admin_services_refresh;
#[cfg(test)]
mod archived_purge_db;
#[cfg(test)]
mod bootstrap;
#[cfg(test)]
mod bootstrap_dispatch_db;
#[cfg(test)]
mod budgeted_dispatch_db;
#[cfg(test)]
mod cancelled_cluster_job_db;
#[cfg(test)]
mod config_planes;
#[cfg(test)]
mod core_jobs_resolve_db;
#[cfg(test)]
mod dispatch_instance_stamp_db;
#[cfg(test)]
mod dispatch_scope_db;
#[cfg(test)]
mod enabled_extensions;
#[cfg(test)]
mod error_variants;
#[cfg(test)]
mod job_config;
#[cfg(test)]
mod job_execution_db;
#[cfg(test)]
mod job_rows_db;
#[cfg(test)]
mod job_schedules;
#[cfg(test)]
mod jobs;
#[cfg(test)]
mod jobs_db;
#[cfg(test)]
mod late_owner_db;
#[cfg(test)]
mod licence_checkin;
#[cfg(test)]
mod licence_state_db;

#[cfg(test)]
mod lock_key_collision;
#[cfg(test)]
mod manual_run_lock_db;
#[cfg(test)]
mod models;
#[cfg(test)]
mod oauth_cleanup_job;
#[cfg(test)]
mod orchestration;
#[cfg(test)]
mod owner_disabled_db;
#[cfg(test)]
mod plans;
#[cfg(test)]
mod projection_jobs_db;
#[cfg(test)]
mod reconciler_db;
#[cfg(test)]
mod registration_db;
#[cfg(test)]
mod repository_db;
#[cfg(test)]
mod retention_enforce_db;
#[cfg(test)]
mod retention_holds;
#[cfg(test)]
mod retention_holds_db;
#[cfg(test)]
mod retention_member_target_db;
#[cfg(test)]
mod retention_targets_db;
#[cfg(test)]
mod s5a_runs_db;
#[cfg(test)]
mod sealed_contexts_db;
#[cfg(test)]
mod served;
#[cfg(test)]
mod service_config_manifest;
#[cfg(test)]
mod service_management_behaviour_db;
#[cfg(test)]
mod service_management_db;
#[cfg(test)]
mod start_owner_resolution_db;
#[cfg(test)]
mod state_transitions;
#[cfg(test)]
mod state_verifier_seeded_db;
#[cfg(test)]
mod supervision;
#[cfg(test)]
mod test_extension;
#[cfg(test)]
mod test_jobs;
#[cfg(test)]
mod unit_tests;
#[cfg(test)]
mod unlisted_jobs_db;
#[cfg(test)]
mod vertex_discovery_lifecycle;
