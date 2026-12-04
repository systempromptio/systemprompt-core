//! Unit tests for systemprompt-core-users crate.
//!
//! Test structure mirrors the source file structure:
//! - Source: `crates/domain/users/src/models/mod.rs`
//! - Test: `crates/tests/unit/domain/users/src/models.rs`
//!
//! Tests cover:
//! - UserStatus, UserRole enums and helper methods
//! - User, UserActivity, UserWithSessions, UserSession structs
//! - UserError enum and error handling
//! - BanDuration, BanIpParams, BanIpWithMetadataParams, BannedIp
//! - PromoteResult, DemoteResult enums
//! - UpdateUserParams struct
//! - User to AuthUser conversion
//! - CleanupAnonymousUsersJob (trait methods only)

#[cfg(test)]
mod error;

#[cfg(test)]
mod purge_plan;

#[cfg(test)]
mod purge_ownership;

#[cfg(test)]
mod extension;

#[cfg(test)]
mod jobs;

#[cfg(test)]
mod jobs_db;

#[cfg(test)]
mod models;

#[cfg(test)]
mod repository;

#[cfg(test)]
mod services;

#[cfg(test)]
mod device_cert_reuse;

#[cfg(test)]
mod device_push_db;

#[cfg(test)]
mod authoritative_reads_db;
#[cfg(test)]
mod session_mutations;
#[cfg(test)]
mod session_queries;
#[cfg(test)]
mod session_support;
#[cfg(test)]
mod user_session_activity_db;

#[cfg(test)]
mod ai_session_provider;
#[cfg(test)]
mod gateway_session_mint;
#[cfg(test)]
mod session_provider;
#[cfg(test)]
mod session_store_lifecycle;
#[cfg(test)]
mod session_store_trait_queries;

#[cfg(test)]
mod privacy_fixture;

#[cfg(test)]
mod behavioral_bot_reasons_db;
#[cfg(test)]
mod session_candidates_db;
#[cfg(test)]
mod session_classifier_db;
#[cfg(test)]
mod session_source_default_db;
#[cfg(test)]
mod session_traffic_rollup_db;
#[cfg(test)]
mod user_sessions_retention_db;

#[cfg(test)]
mod daily_activity_db;
