//! [`AgentRunsExtension`]: the agent-runs member and its composition root.
//!
//! It contributes the `agent_runs`, `agent_run_events` and session tables
//! (`session_records`, `session_events`, `session_transcript`,
//! `session_control_queue`, `session_tool_grants`, `session_schedules`), the
//! run-directory retention job, the released-session retention job, the
//! agent runner service, the `a2a` run origin
//! (through [`RunOriginSlot`], which it opens), the session record
//! ([`SessionService`]), approvals ([`ApprovalService`]; the deciding
//! [`ApprovalDecider`](crate::ApprovalDecider) needs the host's governance
//! watch and is provided by the routes' member once the host seeds it), the
//! held-call ledger the MCP proxy consults for a remote role's `tools/call`
//! ([`HeldCalls`], sealed and conferred on the kernel under its reserved
//! row, so no other member can provide it, and conferred on the files
//! surface as the document routes' `DriveHeldWrites` under its own row) and
//! their timeout job, the held-call and session visibility it contributes to
//! the [`VisibilitySlot`] for the owner notice ([`HeldCallVisibility`]),
//! scheduled sessions ([`ScheduleService`](crate::schedules::ScheduleService)),
//! their fire job and the schedule visibility it contributes to the same slot
//! for a failed fire's notice ([`ScheduleVisibility`]), and the
//! `Remote` runtime ([`RemoteRunHandler`], [`RemoteSessions`] as the node's
//! [`DynSessionRuntime`]). The `Remote` launcher is the composition's
//! [`DynRoleLauncher`]; a node provided none refuses `Remote` starts. A
//! provided [`DynAgentPromptSource`] names the agent prompt each role runs
//! for its owner; with none, every role runs the agent's own prompt. A
//! provided [`DynAgentOverrideSource`] names each owner's override of the
//! agent (prompt, model, skill and MCP server scope); with none, nothing is
//! overridden.
//! The `Remote` switch and the delegated cgroup parent are the profile's
//! `remote:` block ([`RemoteProfile`]); a start-up warning names what the
//! security review still owes whenever `Remote` is on. Whether the session
//! record takes a device's published local sessions is the profile's
//! `device_sessions:` block ([`DeviceSessionsProfile`]).
//!
//! It contributes the `agent_settings` toolset (`propose_settings_change`)
//! to the MCP host's `ToolsetSlot`.
//!
//! It is the crate's composition root: it provides the
//! [`AgentRunRepository`], the [`DynAgentRunLauncher`] over it and the
//! [`AgentRunRetention`] window the retention job reads, narrowed from the
//! sealed runtime `Config`. The `admin
//! agents run` child host hands that launcher to its A2A server, the agent-runs
//! routes and the run-directory retention job read the repository, and the one
//! runner service, [`AgentRunnerService`], runs every admitted member's
//! declared origin ([`RunOrigins`]), building each origin's hooks scoped to its
//! owner. The launcher is provided after governance, once the slot is built,
//! because it admits each queued run's origin. The runner factory reads the
//! sealed runtime `Config` and signing keys from the full resolver and binds
//! the keys into the run-credential issuer, so the service's runtime context
//! needs neither.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_config::paths::AppPaths;
use systemprompt_database::DbPool;
use systemprompt_extension::VisibilitySlot;
use systemprompt_extension::prelude::*;
use systemprompt_extension::reserved::HELD_CALL_LEDGER_ROW;
use systemprompt_extension::revision_bundles::DynRevisionBundleSource;
use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::{DeviceSessionsProfile, RemoteProfile};
use systemprompt_mcp_host::contract::ToolsetSlot;
use systemprompt_oauth::repository::OAuthRepositories;
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::{DynAgentRunLauncher, RunnerService};

use crate::approvals::{ApprovalService, ApprovalTimeoutJob, HeldCallVisibility, HeldCalls};
use crate::contract::{RunOriginSlot, RunOrigins};
use crate::launcher::RepositoryRunLauncher;
use crate::remote::{
    DynAgentOverrideSource, DynAgentPromptSource, DynRoleLauncher, RemoteReleasedReaperJob,
    RemoteRunHandler, RemoteRunParts, RemoteRuntimeConfig, RemoteSessions,
};
use crate::repository::AgentRunRepository;
use crate::retention::{AgentRunDirsCleanupJob, AgentRunRetention};
use crate::runner::{AgentRunnerService, AgentRunnerSources, a2a_origin};
use crate::schedules::{ScheduleVisibility, SessionScheduleJob};
use crate::sessions::{DynSessionRuntime, SessionRepository, SessionService};

const DRIVE_HELD_WRITES_ROW: ConferralName = ConferralName::new("drive-held-writes");

#[derive(Debug, Clone, Copy, Default)]
pub struct AgentRunsExtension;

impl Extension for AgentRunsExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "agent_runs",
            name: "Agent runs",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        schemas(c);
        remote(c);
        c.slot::<RunOriginSlot>().origin(a2a_origin());
        crate::mcp::contribute(c.slot::<ToolsetSlot>());
        c.slot::<VisibilitySlot>()
            .seam(
                HeldCallVisibility::KINDS,
                crate::provides::held_call_visibility,
            )
            .seam(
                ScheduleVisibility::KINDS,
                crate::provides::schedule_visibility,
            );
        c.migrations(extension_migrations!())
            .provide(
                |r: &Resolved<'_>| -> Result<AgentRunRepository, ProvideError> {
                    Ok(AgentRunRepository::new(&r.get::<DbPool>()?))
                },
            )
            .provide(|r: &Resolved<'_>| -> Result<SessionService, ProvideError> {
                let admit = r
                    .optional::<Arc<DeviceSessionsProfile>>()
                    .is_some_and(|operator| operator.admit);
                Ok(SessionService::new(
                    SessionRepository::new(&r.get::<DbPool>()?),
                    r.optional::<DynSessionRuntime>(),
                )
                .admitting_device_sessions(admit))
            })
            .provide(crate::provides::approval_service)
            .provide_conferred(HELD_CALL_LEDGER_ROW, HeldCalls::provide)
            .provide_conferred(DRIVE_HELD_WRITES_ROW, HeldCalls::provide_drive_writes)
            .provide(
                |r: &Resolved<'_>| -> Result<AgentRunRetention, ProvideError> {
                    let config = r.get::<Arc<Config>>()?;
                    Ok(AgentRunRetention::of(&config))
                },
            )
            .provide_after_governance(
                |r: &Resolved<'_>| -> Result<DynAgentRunLauncher, ProvideError> {
                    let runs = r.get::<AgentRunRepository>()?;
                    let origins = r.get::<Arc<RunOrigins>>()?;
                    Ok(Arc::new(RepositoryRunLauncher::new(runs, origins)))
                },
            )
            .runner_service(
                |r: &Resolved<'_>| -> Result<Arc<dyn RunnerService>, FactoryError> {
                    let origins = r
                        .get::<Arc<RunOrigins>>()?
                        .runtimes(r)
                        .map_err(|error| FactoryError::Failed(Box::new(error)))?;
                    Ok(Arc::new(AgentRunnerService::new(
                        &r.get::<DbPool>()?,
                        r.get::<Arc<OAuthRepositories>>()?.as_ref(),
                        &r.get::<Arc<Config>>()?,
                        r.get::<Arc<AppPaths>>()?.as_ref(),
                        AgentRunnerSources {
                            signing_keys: r.get::<SigningKeys>()?,
                            harness: r.optional::<DynRevisionBundleSource>(),
                            origins,
                        },
                    )))
                },
            )
            .job(AgentRunDirsCleanupJob)
            .job(ApprovalTimeoutJob)
            .job(SessionScheduleJob)
            .job(RemoteReleasedReaperJob);
        remote_handler(c);
        Ok(())
    }
}

fn schemas(c: &mut Contributions<'_>) {
    c.schema(
        SchemaDefinition::new("agent_runs", include_str!("../schema/agent_runs.sql"))
            .with_required_columns(vec![
                "id".into(),
                "user_id".into(),
                "status".into(),
                "request".into(),
                "lease_until".into(),
            ]),
    )
    .schema(
        SchemaDefinition::new(
            "agent_run_events",
            include_str!("../schema/agent_run_events.sql"),
        )
        .with_required_columns(vec!["run_id".into(), "seq".into(), "kind".into()]),
    )
    .schema(
        SchemaDefinition::new(
            "session_records",
            include_str!("../schema/session_records.sql"),
        )
        .with_required_columns(vec![
            "context_id".into(),
            "user_id".into(),
            "mode".into(),
            "provenance".into(),
            "state".into(),
        ]),
    )
    .schema(
        SchemaDefinition::new(
            "session_events",
            include_str!("../schema/session_events.sql"),
        )
        .with_required_columns(vec!["context_id".into(), "seq".into(), "event".into()]),
    )
    .schema(
        SchemaDefinition::new(
            "session_transcript",
            include_str!("../schema/session_transcript.sql"),
        )
        .with_required_columns(vec![
            "context_id".into(),
            "turn".into(),
            "position".into(),
            "client_part".into(),
        ]),
    )
    .schema(
        SchemaDefinition::new(
            "session_control_queue",
            include_str!("../schema/session_control_queue.sql"),
        )
        .with_required_columns(vec![
            "device_id".into(),
            "seq".into(),
            "context_id".into(),
            "command".into(),
        ]),
    )
    .schema(
        SchemaDefinition::new(
            "session_tool_grants",
            include_str!("../schema/session_tool_grants.sql"),
        )
        .with_required_columns(vec!["context_id".into(), "tool".into()]),
    )
    .schema(
        SchemaDefinition::new(
            "session_schedules",
            include_str!("../schema/session_schedules.sql"),
        )
        .with_required_columns(vec!["id".into(), "user_id".into(), "cron".into()]),
    );
}

fn remote(c: &mut Contributions<'_>) {
    c.provide(
        |r: &Resolved<'_>| -> Result<RemoteRuntimeConfig, ProvideError> {
            let paths = r.get::<Arc<AppPaths>>()?;
            let node = r.get::<Arc<Config>>()?.instance_id.clone();
            let mut config = RemoteRuntimeConfig::provisional(paths.storage().data(), node);
            if let Some(operator) = r.optional::<Arc<RemoteProfile>>() {
                config = config.with_operator(&operator);
            }
            config.warn_when_enabled();
            Ok(config)
        },
    )
    .provide(|r: &Resolved<'_>| -> Result<RemoteSessions, ProvideError> {
        Ok(RemoteSessions::new(
            r.get::<RemoteRuntimeConfig>()?.per_node_sessions,
        ))
    })
    .provide(
        |r: &Resolved<'_>| -> Result<DynSessionRuntime, ProvideError> {
            Ok(Arc::new(r.get::<RemoteSessions>()?))
        },
    );
}

// Why: core runs each phase's provide fns in member order, and the launcher's
// member (the facade's remote runtime) comes after this one because it reads
// this member's session service; read in the early phase, the launcher is
// always absent and every node reports Remote unavailable.
fn remote_handler(c: &mut Contributions<'_>) {
    c.provide_after_governance(
        |r: &Resolved<'_>| -> Result<RemoteRunHandler, ProvideError> {
            Ok(RemoteRunHandler::new(RemoteRunParts {
                config: r.get::<RemoteRuntimeConfig>()?,
                sessions: r.get::<SessionService>()?,
                approvals: r.get::<ApprovalService>()?,
                store: ApprovalRepository::new(r.get::<DbPool>()?.write_pool().as_ref().clone()),
                running: r.get::<RemoteSessions>()?,
                launcher: r.optional::<DynRoleLauncher>(),
                targets: crate::remote::HeldTargets::provide(r)?,
                tasks: r.tasks().clone(),
                schedule_notices: crate::provides::scheduled_session_notices(r)?,
                agent_prompt: r.optional::<DynAgentPromptSource>(),
                agent_override: r.optional::<DynAgentOverrideSource>(),
            }))
        },
    )
    .provide_after_governance(crate::provides::schedule_service);
}
