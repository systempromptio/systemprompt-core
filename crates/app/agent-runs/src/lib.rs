//! `systemprompt-agent-runs` — durable, leased, governed coding-agent runs
//! across hosts.
//!
//! A product (an agent farm, a workflow engine) declares a run origin through
//! [`RunOriginSlot`] and queues a [`RunRequest`] as a `agent_runs` row under
//! it. Core's runner service claims it, prepares a private [`RunLayout`],
//! issues the run ephemeral credentials so every gateway call is attributed,
//! spawns the host named by [`HostKind`] as an owned supervised subprocess and
//! decodes its event stream into [`RunEvent`]s, ending in a [`RunOutcome`].
//!
//! Hosts implement [`HeadlessHost`]; [`host_for`] resolves one, and `OpenCode`
//! and Hermes resolve to [`Execution::Unsupported`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.
#![cfg_attr(docsrs, feature(doc_cfg))]

mod macros;
mod provides;

pub mod a2a;
pub mod approvals;
pub mod contract;
pub mod credentials;
pub mod error;
pub mod event;
pub mod execute;
pub mod extension;
pub mod governance;
pub mod host;
pub mod launcher;
pub mod layout;
pub mod lease;
pub mod mcp;
pub mod notify;
pub mod outcome;
pub mod remote;
pub mod repository;
pub mod request;
pub mod retention;
pub mod runner;
pub mod schedules;
pub mod service;
pub mod sessions;

pub use a2a::{TaskUpdate, task_events};
pub use approvals::{ApprovalDecider, ApprovalService, ApprovalTimeoutJob};
pub use contract::{
    AdmittedOrigin, AfterRun, BeforeRun, OriginRuntime, RunHookError, RunHooks, RunOriginDecl,
    RunOriginSlot, RunOrigins,
};
pub use credentials::{IssueRunCredentials, RunCredentials};
pub use error::{AgentRunsError, AgentRunsResult};
pub use event::{HookDecision, RunEvent, RunEventKind, RunEventPayload, RunnerLevel};
pub use execute::{
    DiffEntry, DiffKind, DiffSummary, EventSink, ExecuteParams, RunReport, execute,
    execute_with_host,
};
pub use extension::AgentRunsExtension;
pub use host::{
    Execution, ExitInfo, HeadlessHost, HostCapabilities, HostEvent, HostInvocation, PrepareContext,
    VersionRequirement, host_for,
};
pub use launcher::RepositoryRunLauncher;
pub use layout::RunLayout;
pub use outcome::{ErrorClass, RunOutcome, RunStatus};
pub use remote::{RemoteRunHandler, RemoteRuntimeConfig, RemoteSessions, RemoteStartError};
pub use repository::{AgentRunRepository, AgentRunRow};
pub use request::{HarnessRef, HostKind, McpServerSpec, PermissionMode, RunRequest, TrafficClass};
pub use retention::AgentRunRetention;
pub use runner::{
    AGENT_RUN_ORIGIN_KIND, AgentRunHandler, AgentRunnerConfig, AgentRunnerService,
    AgentRunnerSources,
};
pub use schedules::{ScheduleError, ScheduleService};
pub use sessions::{
    DynSessionRuntime, PolicyRefusal, SessionRuntime, SessionService, SessionsError, opening_title,
};
