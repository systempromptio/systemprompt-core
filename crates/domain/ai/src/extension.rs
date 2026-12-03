//! [`AiExtension`]: contributes the AI tables and migrations, the values it
//! provides, and the AI jobs, retention purges and rollup drains.
//!
//! Open: the request attribution lookup, database-only and keyed by the
//! caller's own request, and `DynAiUsageReport`, the usage and cost reports
//! over this member's report views that the analytics commands read.
//!
//! Sealed (kernel code and core provide fns read them; no member command,
//! job, runner, plane or route state does):
//! - `DynToolCallIntentClaims`: claim and release take any call id and
//!   execution, so only the mcp member's tool-executions provide (the mcp
//!   member requires it) and the API's MCP proxy (optionally: without the ai
//!   member no claim is attempted) read it;
//! - `Arc<AiRepositories>`: it holds the at-rest cipher that decrypts users'
//!   personal provider keys, keyed from the sealed secret store;
//! - `DynSafetyFindingsReader` and `DynCatalogMigrationPort`, the two ports the
//!   `logs governance report` and `admin config migrate --data` kernel commands
//!   read;
//! - after governance, the process's one `DynAiProvider`: the [`AiService`]
//!   over the catalog, the sealed connector token cache and provider-key
//!   lookup, the sealed AI session provider the `users` member provides (read
//!   optionally: without it every call refuses), a sealed `Arc<dyn
//!   ToolProvider>` when one is provided (read optionally: without it the
//!   service lists and runs no tools) and the agent member's context
//!   materializer (optional). When the catalog serves no default model it is
//!   [`InferenceNotConfigured`], which answers every call with a typed
//!   configuration error;
//! - after governance and before it, the same `Arc<AiService>` the provider is,
//!   for provide fns that embed (the knowledge index); withheld when no
//!   inference is configured, so a reader takes it as absent;
//! - after governance, `DynProfileUsageSource`: the profile usage windows of
//!   any user, read by the profile route and page, with the agent member's
//!   recent-conversation report when it is provided (read optionally: without
//!   it the summary lists no recent conversations).
//!
//! Its schema names no table of an optional member: the tool-call intent's
//! execution id is a soft link to the mcp member's executions, and the
//! rollups read the agent of a task from `ai_task_agents`, which the agent
//! member fills.
//!
//! [`AiService`]: crate::AiService
//! [`InferenceNotConfigured`]: crate::services::core::InferenceNotConfigured
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_extension::profile_usage::DynProfileUsageSource;
use systemprompt_models::attribution::DynRequestAttributionLookup;
use systemprompt_traits::usage_reports::agent::DynAgentActivityReport;
use systemprompt_traits::usage_reports::ai::DynAiUsageReport;
use systemprompt_traits::{
    DynCatalogMigrationPort, DynSafetyFindingsReader, DynToolCallIntentClaims,
};

use crate::repository::{
    AiRequestRepository, AiSafetyFindingRepository, AiUsageReportRepository,
    CatalogMigrationRepository,
};
use crate::services::ProfileUsageService;

#[derive(Debug, Clone, Copy, Default)]
pub struct AiExtension;

impl Extension for AiExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "ai",
            name: "AI",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.domain_config(systemprompt_manifest::validators::AiConfigValidator::boxed);
        for schema in request_schemas().into_iter().chain(gateway_schemas()) {
            c.schema(schema);
        }
        c.reseal_column(systemprompt_extension::ResealColumn {
            table: "user_provider_credentials",
            keys: &["user_id", "credential"],
            ciphertext: "ciphertext",
            layout: systemprompt_extension::SealedLayout::HexText,
        });
        c.migrations(extension_migrations!())
            .provide(
                |r: &Resolved<'_>| -> Result<DynRequestAttributionLookup, ProvideError> {
                    let db = r.get::<DbPool>()?;
                    Ok(Arc::new(AiRequestRepository::new(&db)))
                },
            )
            .provide_sealed(
                |r: &Resolved<'_>| -> Result<DynToolCallIntentClaims, ProvideError> {
                    let db = r.get::<DbPool>()?;
                    Ok(Arc::new(AiRequestRepository::new(&db)))
                },
            )
            .provide_sealed(crate::provides::repositories)
            .provide_conferred(
                ConferralRow::GatewayProviderCredentials,
                crate::provides::personal_credentials,
            )
            .provide_sealed(crate::provides::personal_credential_names)
            .provide_sealed(
                |r: &Resolved<'_>| -> Result<DynSafetyFindingsReader, ProvideError> {
                    let db = r.get::<DbPool>()?;
                    Ok(Arc::new(AiSafetyFindingRepository::new(&db)))
                },
            )
            .provide_sealed(
                |r: &Resolved<'_>| -> Result<DynCatalogMigrationPort, ProvideError> {
                    let db = r.get::<DbPool>()?;
                    Ok(Arc::new(CatalogMigrationRepository::new(&db)))
                },
            )
            .provide_sealed_after_governance(crate::provides::service)
            .provide_sealed_after_governance(crate::provides::inference);
        contribute_usage_reports(c);
        crate::jobs::contribute(c);
        contribute_user_lifecycle(c);
        Ok(())
    }
}

fn contribute_user_lifecycle(c: &mut Contributions<'_>) {
    c.user_purge(UserPurgeTable {
        table: "ai_requests",
        column: "user_id",
        predicate: None,
    });
    c.owner_reassignment(OwnerReassignment {
        table: "ai_requests",
        column: "user_id",
        action: ReassignAction::Update {
            touch: Some("updated_at"),
            keep_target_on: &[],
        },
    });
    c.owner_reassignment(OwnerReassignment {
        table: "ai_quota_buckets",
        column: "subject_id",
        action: ReassignAction::Delete {
            predicate: Some(PurgePredicate {
                column: "subject_kind",
                any_of: &["user"],
            }),
        },
    });
    c.owner_reassignment(OwnerReassignment {
        table: "ai_gateway_thought_signatures",
        column: "user_id",
        action: ReassignAction::Update {
            touch: None,
            keep_target_on: &["conversation_id", "tool_use_id"],
        },
    });
}

fn contribute_usage_reports(c: &mut Contributions<'_>) {
    c.provide(
        |r: &Resolved<'_>| -> Result<DynAiUsageReport, ProvideError> {
            let db = r.get::<DbPool>()?;
            Ok(Arc::new(AiUsageReportRepository::new(&db)))
        },
    )
    .provide_sealed_after_governance(
        |r: &Resolved<'_>| -> Result<DynProfileUsageSource, ProvideError> {
            let db = r.get::<DbPool>()?;
            Ok(Arc::new(ProfileUsageService::new(
                AiUsageReportRepository::new(&db),
                r.optional::<DynAgentActivityReport>(),
            )))
        },
    );
}

fn request_schemas() -> Vec<SchemaDefinition> {
    vec![
        SchemaDefinition::sql_only(include_str!("../schema/ai_request_message_count.sql")),
        SchemaDefinition::new("ai_requests", include_str!("../schema/ai_requests.sql"))
            .with_required_columns(columns(&[
                "id",
                "provider",
                "model",
                "created_at",
                "client_kind",
                "wire_protocol",
                "client_attestation",
                "finish_reason",
                "served_provider",
                "api_key_id",
                "has_offered_tools",
            ])),
        SchemaDefinition::new(
            "ai_request_attributions",
            include_str!("../schema/ai_request_attributions.sql"),
        )
        .with_required_columns(columns(&["request_id", "dimension", "value", "source"])),
        SchemaDefinition::new(
            "ai_request_client_evidence",
            include_str!("../schema/ai_request_client_evidence.sql"),
        )
        .with_required_columns(columns(&["ai_request_id", "kind_source"])),
        SchemaDefinition::new(
            "ai_request_messages",
            include_str!("../schema/ai_request_messages.sql"),
        )
        .with_required_columns(columns(&["id", "request_id", "role"])),
        SchemaDefinition::new(
            "ai_request_tool_calls",
            include_str!("../schema/ai_request_tool_calls.sql"),
        )
        .with_required_columns(columns(&["id", "request_id", "tool_name"])),
        SchemaDefinition::new(
            "ai_tool_catalogs",
            include_str!("../schema/ai_tool_catalogs.sql"),
        )
        .with_required_columns(columns(&["sha256", "tools"])),
        SchemaDefinition::new(
            "ai_request_payloads",
            include_str!("../schema/ai_request_payloads.sql"),
        )
        .with_required_columns(columns(&["ai_request_id", "offered_tools_sha256"])),
        SchemaDefinition::sql_only(include_str!("../schema/ai_request_tool_flag.sql")),
    ]
}

fn gateway_schemas() -> Vec<SchemaDefinition> {
    vec![
        SchemaDefinition::new(
            "ai_safety_findings",
            include_str!("../schema/ai_safety_findings.sql"),
        )
        .with_required_columns(columns(&["id", "ai_request_id", "severity"])),
        SchemaDefinition::new(
            "ai_quota_buckets",
            include_str!("../schema/ai_quota_buckets.sql"),
        )
        .with_required_columns(columns(&[
            "id",
            "subject_kind",
            "subject_id",
            "window_start",
        ])),
        SchemaDefinition::new(
            "ai_gateway_policies",
            include_str!("../schema/ai_gateway_policies.sql"),
        )
        .with_required_columns(columns(&["id", "name", "spec"])),
        SchemaDefinition::sql_only(include_str!(
            "../schema/ai_gateway_policies_cache_notify.sql"
        )),
        SchemaDefinition::sql_only(include_str!("../schema/ai_gateway_policies_provenance.sql")),
        SchemaDefinition::new(
            "ai_gateway_thought_signatures",
            include_str!("../schema/ai_gateway_thought_signatures.sql"),
        )
        .with_required_columns(columns(&[
            "conversation_id",
            "tool_use_id",
            "signature",
            "expires_at",
        ])),
        SchemaDefinition::sql_only(include_str!("../schema/trace_facts_ai.sql")),
        SchemaDefinition::new(
            "ai_task_agents",
            include_str!("../schema/ai_task_agents.sql"),
        )
        .with_required_columns(columns(&["task_id", "agent_name"])),
        SchemaDefinition::new(
            "ai_usage_rollup_hourly",
            include_str!("../schema/ai_usage_rollup_hourly.sql"),
        )
        .with_required_columns(columns(&["bucket", "user_id", "request_count"])),
        SchemaDefinition::new(
            "ai_context_rollup_hourly",
            include_str!("../schema/ai_context_rollup_hourly.sql"),
        )
        .with_required_columns(columns(&["bucket", "context_id", "request_count"])),
        SchemaDefinition::new(
            "ai_gateway_session_rollup_hourly",
            include_str!("../schema/ai_gateway_session_rollup_hourly.sql"),
        )
        .with_required_columns(columns(&["bucket", "session_id", "request_count"])),
        SchemaDefinition::sql_only(include_str!("../schema/report_views.sql")),
        SchemaDefinition::new(
            "user_provider_credentials",
            include_str!("../schema/user_provider_credentials.sql"),
        )
        .with_required_columns(columns(&["user_id", "credential", "ciphertext"])),
        SchemaDefinition::new(
            "ai_catalog_legacy_map",
            include_str!("../schema/ai_catalog_legacy_map.sql"),
        )
        .with_required_columns(columns(&["legacy_provider", "credential"])),
    ]
}

fn columns(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}
