//! Tests touching public surfaces under the `commands` re-exports.

mod admin_access_control_export_db;
mod admin_access_control_public_lifecycle;
mod admin_bootstrap_db;
mod admin_bridge_harness_host_db;
mod admin_bridge_issue_code_db;
mod admin_bridge_signing_rotation;
mod admin_config;
mod admin_config_catalog_discovery;
mod admin_config_catalog_lifecycle;
mod admin_config_dispatcher_fs;
mod admin_config_gateway;
mod admin_config_governance_fs;
mod admin_config_migrate_fold;
mod admin_config_model_list;
mod admin_config_planes_exec;
mod admin_config_planes_registered;
mod admin_config_secret_atomic_fs;
mod admin_config_sections;
mod admin_config_services_fs;
mod admin_config_writes_fs;
mod admin_identity_generate;
mod admin_identity_plain_output_lifecycle;
mod admin_issues_db;
mod admin_issues_triage_db;
mod admin_keys_generate_fs;
mod admin_licence_status_db;
mod admin_services_io;
mod admin_session_login_admin_user_db;
mod admin_session_show;
mod admin_users_apikey_db;
mod admin_users_ban_bulk_db;
mod admin_users_ban_dispatcher_db;
mod admin_users_delete_preview_lifecycle;
mod admin_users_dispatcher_db;
mod admin_users_merge_atomic_db;
mod admin_users_provisioning_db;
mod admin_users_purge_outcome;
mod admin_users_restore_db;
mod admin_users_role_catalog_db;
mod admin_users_role_session_db;
mod admin_users_session_end_db;
mod admin_users_show_db;
mod admin_users_write_db;
mod bridge_signing_key_fingerprint;
mod build_mcp;
mod build_mcp_in_root;
mod compose_render;
mod config_paths_table_output_fs;
mod config_secret;
mod config_validators_exit;
mod core_database_scope_db;
mod core_dispatcher_fs;
mod core_hooks_validate_fs;
mod core_skills_hooks_fs;
mod db_helpers;
mod db_migrate_exec;
mod dispatchers_invalid_input_fs;
mod dispatchers_table_output_fs;
mod infra_services_restart_agents;
mod infrastructure;
mod logs_search_mapping;
mod plugins_dispatcher;
mod rate_limits_diff;
mod rate_limits_dispatcher_fs;
mod rate_limits_preset_commands;
mod rate_limits_presets;
mod scope_binding_verifier;
mod secret_git_credentials;
mod setup_catalog;
mod setup_db_password_stdin;
mod setup_ddl;
mod setup_docker_compose;
mod setup_existing_role;
mod setup_postgres;
mod setup_secrets_collect_fs;
mod setup_secrets_prompts;
mod setup_wizard_helpers;
mod setup_wizard_prompts_fs;
mod users_federated_rekey;
mod web_asset_classification;
mod web_assets_refs;
mod web_assets_sitemap;
mod web_content_type_show_rich_fs;
mod web_content_types;
mod web_content_types_profile_fs;
mod web_content_types_prompts;
mod web_paths_resolution;
mod web_profile_commands_fs;
mod web_prompts;
mod web_template_delete_preservation;
mod web_templates_fs;
mod web_validate_paths_fs;

#[cfg(test)]
#[cfg(test)]
mod cli_pure_helpers;

pub(crate) async fn open_cli_session(
    pool: &systemprompt_database::DbPool,
    user: &systemprompt_identifiers::UserId,
    ttl: chrono::Duration,
) -> Result<systemprompt_identifiers::SessionId, systemprompt_traits::AnalyticsProviderError> {
    let session_id =
        systemprompt_identifiers::SessionId::new(format!("sess_{}", uuid::Uuid::new_v4()));
    let analytics = systemprompt_traits::SessionAnalytics::default();
    systemprompt_traits::SessionProvider::create_session(
        &systemprompt_users::SessionRepository::new(pool),
        systemprompt_traits::CreateSessionInput {
            session_id: &session_id,
            user_id: Some(user),
            analytics: &analytics,
            session_source: systemprompt_identifiers::SessionSource::Cli,
            is_bot: false,
            is_ai_crawler: false,
            expires_at: chrono::Utc::now() + ttl,
        },
    )
    .await?;
    Ok(session_id)
}
