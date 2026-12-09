//! Unit tests for systemprompt-core-mcp crate
//!
//! Tests cover:
//! - Models: ExecutionStatus, ValidationResultType, ToolExecution, ToolStats
//! - Client types: McpConnectionResult, McpProtocolInfo, ValidationResult
//! - Monitoring: HealthStatus, HealthCheckResult, HealthCheckDetails,
//!   ServiceStatus
//! - Orchestrator: McpEvent, EventBus
//! - Middleware: AuthenticatedRequestContext, AuthResult
//! - Error: McpError, McpResult

#![allow(clippy::all)]

#[cfg(test)]
mod apps_wire_shape;
#[cfg(test)]
mod artifact_ingest_classify;
#[cfg(test)]
mod artifact_ingest_db;
#[cfg(test)]
mod artifact_ingest_mixed;
#[cfg(test)]
mod artifact_ingest_ownership_db;
#[cfg(test)]
mod capabilities;
#[cfg(test)]
mod capabilities_extended;
#[cfg(test)]
mod client_profile;
#[cfg(test)]
mod client_profile_live;
#[cfg(test)]
mod conformance_wire;
#[cfg(test)]
mod error;
#[cfg(test)]
mod error_classify;
#[cfg(test)]
mod error_display;
#[cfg(test)]
mod error_from;
#[cfg(test)]
mod execution_source_check_db;
#[cfg(test)]
mod execution_source_schema;
#[cfg(test)]
mod extension;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod hop_layer;
#[cfg(test)]
mod intent_claim_db;
#[cfg(test)]
mod jobs_cleanup;

#[cfg(test)]
mod forged_caller;
#[cfg(test)]
mod lib_smoke;
#[cfg(test)]
mod middleware;
#[cfg(test)]
mod model_text;
#[cfg(test)]
mod models;
#[cfg(test)]
mod repository;
#[cfg(test)]
mod resources;
#[cfg(test)]
mod resources_artifact;
#[cfg(test)]
mod resources_extended;
#[cfg(test)]
mod response;
#[cfg(test)]
mod response_extended;
#[cfg(test)]
mod response_redaction_db;
#[cfg(test)]
mod response_ui;
#[cfg(test)]
mod response_unrenderable;
#[cfg(test)]
mod router;
#[cfg(test)]
mod schema;
#[cfg(test)]
mod schema_cli;
#[cfg(test)]
mod services;
#[cfg(test)]
mod state;
#[cfg(test)]
mod tool_executor;
#[cfg(test)]
mod tool_handler;
#[cfg(test)]
mod tool_row_facts_rollup_db;
#[cfg(test)]
mod toolset_host;
#[cfg(test)]
mod toolset_server_calls;
#[cfg(test)]
mod toolset_server_events;
#[cfg(test)]
mod toolset_server_gate;
#[cfg(test)]
mod toolset_server_live;
