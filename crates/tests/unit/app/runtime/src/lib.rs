//! Unit tests for systemprompt-runtime crate
//!
//! Tests cover:
//! - AppContext and AppContextBuilder initialization and accessors
//! - Request span creation with various context configurations
//! - Module installation path resolution
//! - Database path validation
//! - StartupValidator domain registration and validation
//! - DatabaseContext creation and pool management

#![allow(clippy::all)]

#[cfg(test)]
mod agent_host;
#[cfg(test)]
mod agent_server_unavailable;
#[cfg(test)]
mod app_context_parts;
#[cfg(test)]
mod audit_span_seal;
#[cfg(test)]
mod boot;
#[cfg(test)]
mod brain_composition;
#[cfg(test)]
mod brain_consumer_start;
#[cfg(test)]
mod brain_mcp;
#[cfg(test)]
mod brain_mcp_dispatch;
#[cfg(test)]
mod builder_build_live;
#[cfg(test)]
mod builder_extra;
#[cfg(test)]
mod context;
#[cfg(test)]
mod context_host_seeds;
#[cfg(test)]
#[cfg(test)]
mod context_loaders_paths;
#[cfg(test)]
mod context_planes;
#[cfg(test)]
mod context_traits;
#[cfg(test)]
mod database_context;
#[cfg(test)]
mod database_context_live;
#[cfg(test)]
mod display_tests;
#[cfg(test)]
mod documents_actor;
#[cfg(test)]
mod documents_mcp_browse_share;
#[cfg(test)]
mod documents_mcp_conflict_retry;
#[cfg(test)]
mod documents_mcp_content;
#[cfg(test)]
mod documents_mcp_export;
#[cfg(test)]
mod documents_mcp_guide;
#[cfg(test)]
mod documents_mcp_handlers;
#[cfg(test)]
mod documents_mcp_lifecycle;
#[cfg(test)]
mod documents_mcp_lines;
#[cfg(test)]
mod documents_mcp_media;
#[cfg(test)]
mod documents_mcp_people;
#[cfg(test)]
mod documents_mcp_proposals;
#[cfg(test)]
mod documents_mcp_refusal_kinds;
#[cfg(test)]
mod documents_mcp_refusals;
#[cfg(test)]
mod documents_subject_directory;
#[cfg(test)]
mod documents_views_touched;
#[cfg(test)]
mod hb_seams;
#[cfg(test)]
mod hf1_seals;
#[cfg(test)]
mod host_context;
#[cfg(test)]
mod inference_tools;
#[cfg(test)]
mod install_standing_resolution;
#[cfg(test)]
mod kernel_resolve_once;
#[cfg(test)]
mod kernel_sealed_seeds;
#[cfg(test)]
mod kernel_seeds;
#[cfg(test)]
mod link_rig;
#[cfg(test)]
mod links_issuer_errors;
#[cfg(test)]
mod links_mint;
#[cfg(test)]
mod mcp_dispatch;
#[cfg(test)]
mod mcp_health_seal;
#[cfg(test)]
mod member_context_resolution_sheet;
#[cfg(test)]
mod notifications_document_visibility;
#[cfg(test)]
mod subject_source_cell;
#[cfg(test)]
mod wave_h_seams;

#[cfg(test)]
mod admitted_models;
#[cfg(test)]
mod admitted_models_install;
#[cfg(test)]
mod agent_invocations;
#[cfg(test)]
mod brain_live;
#[cfg(test)]
mod broker_calls;
#[cfg(test)]
mod child_conferrals;
#[cfg(test)]
mod conferral_hosts;
#[cfg(test)]
mod core_secret_names;
#[cfg(test)]
mod document_folder_ids_conferral;
#[cfg(test)]
mod document_grants_conferral;
#[cfg(test)]
mod document_token_views;
#[cfg(test)]
mod documents_mcp_attribution;
#[cfg(test)]
mod documents_mcp_browse;
#[cfg(test)]
mod documents_mcp_comment_cells;
#[cfg(test)]
mod documents_mcp_comments;
#[cfg(test)]
mod documents_mcp_context_listing;
#[cfg(test)]
mod documents_mcp_edit_body;
#[cfg(test)]
mod documents_mcp_folders;
#[cfg(test)]
mod documents_mcp_import;
#[cfg(test)]
mod documents_mcp_inbox;
#[cfg(test)]
mod documents_mcp_rig;
#[cfg(test)]
mod documents_mcp_schema;
#[cfg(test)]
mod documents_mcp_shared;
#[cfg(test)]
mod documents_mcp_sharing;
#[cfg(test)]
mod documents_mcp_sizes;
#[cfg(test)]
mod documents_mcp_support;
#[cfg(test)]
mod documents_mcp_upload;
#[cfg(test)]
mod documents_refusal_parity;
#[cfg(test)]
mod error_variants;
#[cfg(test)]
mod ext_fixtures;
#[cfg(test)]
mod factory_scope;
#[cfg(test)]
mod held_call_ledger_conferral;
#[cfg(test)]
mod install_conferrals;
#[cfg(test)]
mod install_route_state;
#[cfg(test)]
mod install_secrets;
#[cfg(test)]
mod issues_mcp_refusals;
#[cfg(test)]
mod issues_mcp_tools;
#[cfg(all(test, unix))]
mod managed_inventory_lifecycle;
#[cfg(test)]
mod mcp_host_serve;
#[cfg(test)]
mod mcp_tool_provider;
#[cfg(test)]
mod oauth_withheld_provides;
#[cfg(test)]
mod plugin_tokens_conferral;
#[cfg(test)]
mod proxy_engine_conferral;
#[cfg(test)]
mod reassignments_conferral;
#[cfg(test)]
mod schema_behind_error;
#[cfg(test)]
mod schema_currency_boot;
#[cfg(test)]
mod schema_held_back_owner;
#[cfg(test)]
mod schema_state;
#[cfg(test)]
mod services_reconcile_decision;
#[cfg(test)]
mod services_reconcile_fetched;
#[cfg(test)]
mod shutdown_request;
#[cfg(test)]
mod startup_validation;
#[cfg(test)]
mod storage_backends;
#[cfg(test)]
mod trace;
#[cfg(test)]
mod upload_grants;
#[cfg(test)]
mod validate_database_path;
#[cfg(test)]
mod validation;
#[cfg(test)]
mod validation_report_extended;
#[cfg(test)]
mod withheld_cascade;
