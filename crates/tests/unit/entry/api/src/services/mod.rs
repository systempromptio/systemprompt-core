//! Unit tests for API services
//!
//! Tests cover:
//! - Health check types (HealthSummary, ModuleHealth)
//! - HealthChecker configuration

mod health;
mod process_departure;
mod process_ownership;
mod process_rendezvous;
mod proxy_oauth_challenge;
mod proxy_resolver;
mod proxy_role_call;
mod server_health_stats;
mod server_metrics;
mod server_ops_metrics;
mod server_reconciliation_verify;
mod server_runner_requirements;
mod server_runner_supervisor;
mod server_shutdown;

mod coverage_agent_reconciliation;
