//! Unit tests for repository modules.
//!
//! Tests cover:
//! - BanDuration enum and methods
//! - BanIpParams builder pattern
//! - BanIpWithMetadataParams builder pattern
//! - BannedIp struct
//! - MergeResult struct

mod authoritative_reads_db;
mod banned_ip;
mod banned_ip_db;
mod device_cert;
mod federated_call_paths;
mod federated_identity;
mod federated_identity_naming;
mod federated_issuer_rekey_db;
mod federated_link_policy_db;
mod federated_provisioned_backfill_db;
mod federated_status_db;
mod ip_session_counts_db;
mod merge_excluded_tables_db;
mod owner_reassignment_alias_db;
mod owner_reassignment_document_names_db;
mod owner_reassignment_folder_names_db;
mod owner_reassignment_merge_db;
mod rate_limit_bucket_db;
mod user;
mod user_identity_db;
mod user_purge_db;
mod user_purge_records_db;
mod user_queries_db;
mod user_sessions_db;
