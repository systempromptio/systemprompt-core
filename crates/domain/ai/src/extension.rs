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
use crate::schemas::{gateway_schemas, request_schemas};
use crate::services::ProfileUsageService;

const GATEWAY_PROVIDER_CREDENTIALS_ROW: ConferralName =
    ConferralName::new("gateway-provider-credentials");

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
                GATEWAY_PROVIDER_CREDENTIALS_ROW,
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
