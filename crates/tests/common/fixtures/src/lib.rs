//! Shared test fixtures for systemprompt-core test crates.
//!
//! A test that needs a database or a DB-backed fixture takes it from the
//! panicking helpers — [`test_database_url`], [`test_db_pool`],
//! [`test_pg_pool`], [`DisposableDb::empty`], [`DisposableDb::with_schema`],
//! [`test_app_context`]. A missing prerequisite fails the test instead of
//! skipping it, because a skipped test reports the same green as one that ran
//! and CI and `just test-shard` always provide `DATABASE_URL`. There is no
//! skip-on-missing form.

pub mod a2a_schema;
pub mod agent;
pub mod agent_reads;
pub mod app_context;
pub mod bootstrap;
pub mod brain;
pub mod catalog;
pub mod cli;
pub mod composed;
pub mod core_listing;
pub mod credential;
pub mod db;
pub mod disposable_db;
pub mod documents;
pub mod error_chain;
pub mod governance;
pub mod host;
pub mod instance;
pub mod jwt;
pub mod keys;
pub mod keystore;
pub mod liveness;
pub mod marketplace;
pub mod messaging;
pub mod net;
pub mod oauth;
pub mod orphans;
pub mod paths;
pub mod pdf;
pub mod poll;
pub mod rate_budget;
pub mod report_ports;
pub mod schema_template;
pub mod scratch_schema;
pub mod secrets;
pub mod seeds;
#[cfg(test)]
mod self_check;
pub mod service_row;
pub mod session_seams;
pub mod slots;
pub mod subprocess;
pub mod usage;
pub mod user;

pub use seeds::AppContextSeeds;
pub use systemprompt::composition::reservations;
pub mod web_config;

pub use agent::{
    a2a_dependencies, a2a_repositories, not_managed_skills, scripted_skills, tool_execution_ledger,
    NotManagedSkills, ScriptedSkills, ToolExecutionLedger,
};
pub use app_context::{
    bound_notification_hub, default_governance_engine, default_governance_watch, files_config,
    fixture_admitted, fixture_admitted_of, fixture_admitted_without,
    fixture_analytics_repositories, fixture_app_context_admitting_device_sessions,
    fixture_app_context_on_bootstrap, fixture_app_context_reloaded_on,
    fixture_app_context_reloaded_with, fixture_app_context_scheduling_admitted,
    fixture_app_context_with_build, fixture_app_context_with_config,
    fixture_app_context_with_extensions, fixture_app_context_with_filter,
    fixture_app_context_with_hook, fixture_app_context_with_hook_over,
    fixture_app_context_with_services, fixture_artifact_ingest, fixture_config,
    fixture_context_builder, fixture_core_members, fixture_event_bridge,
    fixture_fingerprint_repository, fixture_job_context_over, fixture_kernel, fixture_kernel_seed,
    fixture_secret_store, fixture_services_state, fixture_services_view, fixture_session_store,
    fixture_session_usage, fixture_subject_providers, fixture_upstream_issuer, host_admitted,
    install_services_view_at, oauth_repositories, offline_kernel, offline_rate_windows,
    seed_fixture_system_admin_at, test_app_context, test_app_context_on, test_app_context_on_with,
    test_config, test_config_with, user_repository, FixtureSeedParts, FIXTURE_JWT_ISSUER,
    FIXTURE_UPSTREAM_ISSUER,
};
pub use bootstrap::{
    enabled_documents, ensure_messaging_bootstrap, ensure_test_bootstrap, init_documents_bootstrap,
    init_isolated_bootstrap, init_services_bootstrap, init_unloadable_services_bootstrap,
    messaging_config_yaml_with_teams_endpoints, test_boot_active_services_root, test_boot_profile,
    test_boot_services_root, test_messaging_agent, test_skills_root, TestBootstrap,
    FIXTURE_EXTERNAL_URL, FIXTURE_SECRETS_BLOCK, TEST_SLACK_BOT_TOKEN, TEST_SLACK_SIGNING_SECRET,
    TEST_SLACK_WORKSPACE_ID, TEST_TEAMS_APP_ID, TEST_TEAMS_APP_PASSWORD, TEST_TEAMS_TENANT_ID,
    TEST_TEAMS_UNRESOLVABLE_APP_ID, TEST_TEAMS_UNRESOLVABLE_TENANT_ID,
};
pub use brain::{
    fixture_brain, fixture_brain_kernel, fixture_brain_kernel_with, fixture_brain_slot,
    seed_brain_fact,
};
pub use composed::{
    authz_probe_admitted, empty_resolved_kernel, gateway_kernel_seed, gateway_probe_admitted,
    gateway_resolved_kernel, host_probe_admitted, offline_resolved_kernel, probe_admitted,
    resolved_kernel, ComposedParts, Probe,
};
pub use core_listing::reservations_listing;
pub use credential::{
    seed_admin_credential, seed_anonymous_credential, seed_bridge_client_credential,
    seed_bridge_credential, seed_bridge_device_credential, seed_drive_credential,
    seed_fixture_owners, seed_fixture_system_admin, seed_purpose_bound_session, seed_user_row,
    seed_user_row_with_roles, seed_user_session, AuthedFixture, FixtureOwners,
    FIXTURE_SYSTEM_ADMIN_USERNAME,
};
pub use db::{closed_db_pool, lazy_pg_pool, test_database_url, test_db_pool, test_pg_pool};
pub use disposable_db::DisposableDb;
pub use documents::{
    document_link_tokens, documents_handles, fixture_documents_admitted, fixture_documents_runtime,
    fixture_documents_runtime_configured, fixture_documents_runtime_on,
    fixture_documents_runtime_with, fixture_notification_sink, fixture_notifications,
    notifications_service,
};
pub use error_chain::error_chain;
pub use governance::{apply_governance, apply_governance_plane, record_plane_applied};
pub use host::{host_child_env, services_hosting};
pub use instance::{unique_agent_name, unique_instance, unique_name, unique_service_name};
pub use jwt::{
    browser_session_cookie, fixture_caller_verification, fixture_health_probe,
    fixture_hop_identity, fixture_mcp_spawn, fixture_request_authenticator,
    fixture_verification_keys, fixture_verified_caller, mint_admin_jwt, mint_bridge_jwt,
    mint_bridge_jwt_for, mint_mcp_hop, mint_mcp_hop_identity, session_cookie_with,
    test_ed25519_signing_keys, test_oauth_signing, test_signing_keys, test_token_authority,
};
pub use keys::{
    ed25519_test_key, next_test_key, test_key, AUTHORITY_KEY_INDEX, ROTATING_KEY_COUNT,
};
pub use keystore::install_headless_keystore;
pub use liveness::LivePids;
pub use marketplace::{fixture_admitted_with_filter, fixture_managed_repository, FilterMember};
pub use messaging::{agent_error_response_json, agent_reply_response_json, seed_agent_backend};
pub use net::ReservedPort;
pub use oauth::{
    oauth_fixture_pepper, oauth_fixture_repository, pkce_pair, seed_oauth_client,
    OAuthClientFixture, PkcePair, TEST_CLIENT_SECRET, TEST_CLIENT_SECRET_HASH, TEST_REDIRECT_URI,
};
pub use paths::{canonical_tempdir, repo_path, repo_root};
pub use pdf::{parse_pdf, ParsedPdf};
pub use poll::{await_window_headroom, block_on, eventually, settle_background};
pub use report_ports::report_ports_kernel;
pub use scratch_schema::ScratchSchema;
pub use secrets::{
    ensure_test_secrets_bootstrap, fixture_at_rest_cipher, fixture_master_key,
    install_named_secret, master_key_of,
};
pub use service_row::seed_running_service;
pub use subprocess::{
    announce_helper_ready, bounded_output, helper, spawn_marked_agent, spawn_marked_child,
    test_spawner, Helper, MarkedChild, HELPER_READY_ENV,
};
pub use systemprompt_test_migrate::{
    admitted_member, core_members, install_core_schemas, schema_admitted, InstallError,
};
pub use usage::{usage, usage_update, UsageBuilder};
pub use user::{
    fixture_logging_runtime, fixture_system_admin, merging_user_service, unique_user_id,
};
pub use web_config::{web_config, WEB_CONFIG_YAML};
