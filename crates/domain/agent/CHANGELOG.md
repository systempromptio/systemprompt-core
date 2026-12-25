# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.90.0] - 2026-12-17

### Breaking

- `AgentEnvironmentParams` and `BuildAgentCommandParams` gain `profile_variables`, the variables the profile interpolates. Migrate a struct literal by adding the field (`Profile::referenced_variables(path)?`, or `&[]`).

### Fixed

- A spawned agent inherits every environment variable its profile interpolates.

## [0.84.0] - 2026-11-20

### Added

- `ContextProviderService` implements `ContextDirectory`; `ContextRepository::{find_owned_name, owned_names}`.

## [0.81.0] - 2026-11-12

### Breaking

- Task, message and artifact access goes through owner-checked handles (`OwnedTask`, `OwnedArtifact`, `OwnedContext`, `RuntimeTask`); the `TaskId`-keyed repository functions, `MessageService` and their parameter structs are removed. Migrate by resolving an owned handle before reading or writing.
- `AgentAuth.signing_keys` is replaced by `verification_keys`, `SpawnEnvironment` gains `verification_keys` and `services`, and `BuildAgentCommandParams` and `AgentEnvironmentParams` gain `secrets_env`. Migrate by passing `signing_keys().keyring()`.
- An agent receives only the database URLs, the verification keys, its model's provider credentials and the secrets granted under `secrets:`. Migrate by granting every custom secret its tools read.
- `AgentServiceError` gains `PlanTooLarge`. Migrate by adding the match arm.

## [0.77.0] - 2026-11-01

### Changed

- Builds clean under stable Rust 1.99.1 clippy; no API change.

## [0.73.0] - 2026-10-25

### Breaking

- `ConfigAuthoringError::{NoDefaultModel, NoModelForProvider, ModelNotServable, Catalog, DefaultCatalog}` replace `NoDefaultProvider`, `NoDefaultModel(String)` and `ProviderCatalog`: an agent created with a provider and no model takes the first model core's default catalog deploys on it; with no provider it takes `gateway.default_model` and the provider of its first enabled deployment.
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.
- `a2a_server::Server::new` (`AgentServer::new`) is synchronous and no longer takes the `DbPool`; `AgentOAuthState::new` takes a trailing `SigningKeys`; `agent_orchestration::process::spawn_detached` takes the `&Spawner` and `&SpawnEnvironment` after `paths`. `batch_builders::{build_messages, build_artifacts}` and `registry::security::override_oauth_urls` are generic over the map's `S: BuildHasher`. Migrate by dropping the pool and `.await` from `Server::new`, passing the context's signing keys and spawner, and letting the hasher parameter infer.

## [0.70.0] - 2026-10-18

### Changed

- `ensure_context` skips a context touched within the last minute.

### Fixed

- The A2A run stream follower runs on the server's task tracker and is drained at shutdown.

## [0.66.0] - 2026-10-13

### Breaking

- A2A 1.0.1 JSON-RPC binding: `A2A_PROTOCOL_VERSION` is `"1.0"` and requests without `A2A-Version: 1.0` are refused with `-32009`. Streams emit `StreamResponse` frames, `SendMessage` returns `SendMessageResult`, and error `data` is `google.rpc.ErrorInfo`. Agent YAML `card.security` is `card.security_requirements` and `card.supports_authenticated_extended_card` is `card.capabilities.extended_agent_card`. Migration 016 moves stored `TASK_STATE_PENDING` rows to `SUBMITTED` and `TASK_STATE_UNKNOWN` rows to `FAILED`.

### Added

- **Agent runs.** An agent whose `metadata.agent_run` holds a `RunRequest` template, served by a process whose `AgentState` carries an `AgentRunLauncher` (`AgentState::with_agent_run_launcher`, `agent_run_launcher()`), answers `message/send` and `message/stream` by persisting a `Submitted` task and queuing a run (`origin_kind` `a2a`, `origin_id` the task id) with the message text as its `prompt`; the streaming call answers with one event carrying that task. `tasks/cancel` on such a task cancels the run through the launcher. Continuing an existing task this way is refused. Without a launcher or the metadata, behaviour is unchanged.
- `TaskRepository::transition_task_in_tx(tx, task_id, state, at)` (and the free `repository::task::transition_task_in_tx`): the versioned, `can_transition_to`-validated task transition inside a caller's transaction, so a run moves its task in the same commit as its own row.
- `ListTasks`, bound to the caller, with `contextId`/`status` filters and `pageSize`/`pageToken` paging.
- **Context counters.** `user_contexts` gains `task_count`, `message_count` and `last_message_at`, kept by statement triggers on `agent_tasks` and `task_messages` (additive on insert, an exact recount through `refresh_user_context_counters` on delete or move). Counter writes no longer bump `updated_at`. `list_contexts_with_stats` reads the columns and the new `get_context_with_stats` fetches one row, so `ContextProvider::get_context` no longer lists every context. `trace_facts_agent(keys)` and statement triggers on `agent_tasks` feed the `trace_facts` projection. Migration 015 adds the columns (NULL = pending) and queues every context and task trace.

## [0.63.0] - 2026-10-07

### Breaking

- `AgentServiceError::Internal` is removed (match e.g. `ToolFailed`, `StreamFailed`, `SkillNotOnDisk`); `ArtifactError::Transform` is replaced by `MissingArtifactType { tool_name }` and `ArtifactNotObject { found }`; `AgentError::Config(String)` is replaced by `AgentError::EmptyCorsAllowlist` and `AgentError::Validation` is removed. Migrate by matching the structured variants.
- `PortService::cleanup_port_if_needed` takes the `&AgentName` whose port is reclaimed and `AgentLifecycle::validate_prerequisites` takes the agent name first; a port holder is stopped only when it carries that agent's spawn marker, and any other holder is refused with `OrchestrationError::PortHeldByForeignProcess`. `PortService::{kill_process_on_port, cleanup_agent_ports, verify_all_ports_available}`, `port_service::{find_process_using_port, get_process_info, is_agent_process, ProcessInfo}` and the `process` signal helpers are removed. Migrate by calling `cleanup_port_if_needed`, and `systemprompt_loader::subprocess::{pids_listening_on, owns}` for an identity check.
- Repository lookups that may find nothing take the `find_` prefix: `AgentServiceRepository::get_agent_status`, `ArtifactRepository::get_artifact_by_id` and `TaskRepository::{get_task, get_task_context_info}` are now `find_agent_status`, `find_artifact_by_id`, `find_task` and `find_task_context_info`.
- `validate_oauth_for_request` returns a typed `AuthenticatedCaller`, and the A2A JSON-RPC error builder returns typed envelopes: `build` returns `JsonRpcErrorResponse`, `build_as` returns `JsonRpcResponse<T>`, and `build_with_status` pairs the status with the typed envelope. None returns a `serde_json::Value`.
- `AgUiEventBuilder` text-message and tool-call constructors take `MessageId`/`AiToolCallId` instead of strings.
- Agent, service and tool identities are typed (`AgentName`, `SkillId`, …) across the service and repository APIs, and the `TransportProtocol` alias is removed (use `ProtocolBinding`).
- Services manifest types are imported from `systemprompt-manifest` instead of `systemprompt_models::{services, config, profile}`; the plan-step `ToolCallResult` is `PlannedToolResult`.

### Changed

- Every statement on the `services` table goes through `ServiceRepository` (`upsert_service_process`); agent supervision lists only its own module's rows and reads one `AgentServiceStatus` enum, so an `error` row reads as failed without a write.
- Agent children are supervised through `systemprompt_loader::subprocess`, and the A2A message worker spawns through `OwnedTask`.
- The AI provider is held through the shared `DynAiProvider` alias; repository errors use the structured `RepositoryError` variants and errors are propagated with their sources instead of being logged on the way up; JSON-RPC error details are logged as a structured field.

### Fixed

- Port 0 is never resolved to a process when reclaiming an agent port, and a failed readiness check kills the spawned process.
- Corrupt task metadata or a missing `agent_name` surfaces as `InvalidData`; a `Config::get()` failure no longer enables `dev_only` agents.
- The default agent card no longer advertises push notifications; `SubscribeToTask`/`GetExtendedAgentCard` return JSON-RPC `-32004`. Empty required-scope lists are denied explicitly in the A2A check.

### Removed

- The agent event bus, monitor cleanup passes and the daemon loop, which had no production callers.

## [0.60.0] - 2026-09-23

### Removed

- Migration `014_retire_reporting_capture` drops the reporting capture triggers and `reporting_source_*` views on `agent_tasks`, `task_messages` and `user_contexts` (with `lock_agent_reporting_sources` and `reporting_task_is_retained`); `reporting_capture.sql` and `reporting_privacy.sql` leave the declarative schema.

## [0.59.0] - 2026-09-22

### Removed

- Eight prefix-duplicate indexes across `agent_tasks`, `artifact_parts`, `context_agents`, `message_parts`, `task_artifacts`, `task_messages` and `user_contexts` (migration `013_prune_prefix_duplicate_indexes`), each a strict column prefix of a non-partial covering index on the same table. The `CREATE INDEX` lines go from the base schema in the same change, because the declarative phase runs after migrations and would otherwise recreate them before the server finished starting.

### Changed

- `reporting_capture` runs once per statement over transition tables rather than once per row, and agent top errors are grouped on `analytics_report_agent_tasks.error_message` now that the `logs` projection is gone.

## [0.56.0] - 2026-09-18

### Changed

- The two A2A stream emitters (`processing::ai_executor::emit`, `ExecutionContext::emit`) annotate their `map_err(|_closed| StreamClosed)` with `// Why: discard-ok` for `lint-swallowed-errors`; no behaviour change.

## [0.55.0] - 2026-09-17

### Added

- `artifact_transformer::type_inference` recognises `ArtifactType::ToolResult`.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `A2ARepositories::new(db, A2aDependencies { session_usage, instance_id, managed_skills, tool_executions })` — the managed-skill resolver and the MCP tool-execution lookup (`systemprompt_traits::ToolExecutionLookup`) are required collaborators; `managed_skill_resolver()` returns the resolver directly. Migrate by building the dependencies at the composition root.
- **Breaking:** `AgentState::new(.., webhooks: DynWebhookBroadcaster)`; the process-global webhook broadcaster (`install_for_test`, `broadcast_agui_event`, `broadcast_a2a_event`) is removed. `WebhookContext::new(broadcaster, user_id, token)` / `WebhookContext::for_request(broadcaster, &RequestContext)` bind it per request; `HttpWebhookBroadcaster::{new, from_config}` build the production client once with a timeout. `WebhookBroadcaster` gains `broadcast_lifecycle(LifecycleEvent, token)`; the lifecycle broadcasts in `streaming::broadcast` take a `&WebhookContext`.
- **Breaking:** `MessageProcessor::new(repositories, ai_service, webhooks)`; `SkillService::new(managed, execution_step_repo, webhooks)` (the `with_*` builders and `list_skill_ids` are removed; `load_skill_metadata(skill_id, owner)` resolves through the managed authority); `ArtifactPublishingService::new(&A2ARepositories, Arc<SkillService>)`; `publish_from_a2a(.., owner)`.
- **Breaking:** `MessageProcessor::handle_message_with_runtime(HandleMessageParams { .., active_tasks })` and `ProcessMessageStreamParams.cancel: CancellationToken`; `process_message_stream` returns an owned `MessageStream { events, worker, cancel }` and `StreamEvent::Cancelled` is a terminal event. `persist_completed_task` returns `PersistOutcome { task, undelivered_broadcasts }`.
- **Breaking:** `Server::run(shutdown)` takes the shutdown future and waits for the active stream workers; `ProcessEventsParams { stream, .. }` (no `chunk_rx` / `request_id`), `EmitRunStartedParams` drops `request_id`.
- **Breaking:** `ContextRepository::ensure_legacy_context(system_admin)` replaces `ensure_system_context`; the legacy context is the only row whose owner can be rebound.
- **Breaking:** `TaskConstructor::construct_task_from_task_id` returns `Option<Task>`; `batch_builders::{build_messages, build_artifacts, build_execution_steps}` return `Result`; `TaskRepository::persist_messages(PersistMessagesTxParams)` replaces the raw-SQL `persist_message_with_tx` / `get_next_sequence_number_in_tx`; `MessageService::create_tool_execution_message` returns a `MessageId`.
- **Breaking:** `AgentServiceRepository::register_agent` / `register_agent_starting` and `AgentDatabaseService::{register_agent, register_agent_starting, update_agent_running}` return `()`; `mark_crashed` / `mark_error` collapse into `AgentDatabaseService::mark_failed` (the repository keeps `mark_error`); `AgentReconciler::reconcile_starting_services` is removed. A pid that does not fit the `services.pid` column is `RepositoryError::InvalidData`.
- **Breaking:** `process::command::build_agent_environment(&AgentEnvironmentParams, lookup)`; `registry::load_agent_skills_from_dir` returns `AgentResult` and `to_agent_card` fails when an advertised skill cannot be loaded; `ConfigAuthoringError::{NoDefaultProvider, NoDefaultModel, ServicesConfig}` replace the hard-coded provider/model defaults on `create`.
- **Breaking:** `handlers::request::handle_agent_request(State, Option<Extension<RequestContext>>, HeaderMap, Bytes)` and the POST router carries `DefaultBodyLimit::max(A2A_MAX_REQUEST_BODY_BYTES)` (8 MiB, 413 when exceeded). `validation::validate_message_context(message, &UserId, ..)` / `validate_task_owner` return `ContextValidationError`.
- **Breaking:** `WebhookService::new` returns `IntegrationResult<Self>` and `WebhookService` no longer implements `Default`; a guarded client that cannot be built is an error at construction rather than a disabled delivery path. Migrate by propagating the error.
- **Breaking:** `StreamEvent::ToolResult { ai_tool_call_id: AiToolCallId, result }` names the LLM tool-call id it broadcasts instead of a `call_id: String`. Migrate by matching the typed field.

### Added

- `repository::AgentOwnerReassignment` implements `systemprompt_traits::OwnerReassignment` over `user_contexts`, `agent_tasks` and `task_messages` in one transaction.
- `services::a2a_server::ActiveTasks` — the per-server registry of running message pipelines (`register`, `cancel`, `is_running`, `wait_until_finished`, `tracker`).
- `services::a2a_server::processing::message::extract_message_content` — the single message→model-content converter.
- The extension installs `reporting_capture.sql` / `reporting_privacy.sql` (migration 012): `reporting_source_agent_tasks`, `reporting_source_task_messages` and `reporting_source_user_contexts` views with transactional capture triggers feeding the analytics projections.

### Changed

- The `services` table is declared by the database extension; the agent extension lists it as a cross-extension table for its migrations.
- `GetTask` and `CancelTask` are bound to the caller: a task owned by another user answers `-32001 Task not found`; `CancelTask` cancels the running pipeline (or persists `Canceled` directly), refuses a terminal task with `-32002`, and returns the persisted task instead of a synthetic one.
- A task is marked `Completed` in the same transaction as its messages; a persistence failure leaves it `Working` and it is then recorded and announced `Failed` exactly once. Every stream emits exactly one `final: true` status frame (completed, failed or canceled) through one typed emitter.
- Stream events use bounded `send().await` backpressure; a closed consumer stops the pipeline (`AgentServiceError::StreamClosed`) instead of dropping chunks and completing a truncated task. Execution-step persistence failures propagate.
- A withheld or unavailable managed skill fails `build_ai_messages`; a history-load failure fails the request instead of answering without context.
- Artifact publishing verifies `mcp_execution_id` through `ToolExecutionLookup`; an unreachable ledger is an error rather than a NULLed id. Artifact webhook failures are reported in `PersistOutcome::undelivered_broadcasts` and no longer fail a committed task.
- Every message-part and artifact-part read path uses one row→`Part` converter: a malformed row is `RepositoryError::InvalidData` on every path, and `FileContent.url` round-trips through `file_uri`. `Artifact.extensions` persist in the metadata `artifact_extensions` key on every path.
- Task metadata that cannot be serialised is `RepositoryError::Serialization`; `delete_task` runs in one transaction; `TaskConstructor` is built once per repository; context events carry the task's `last_modified`.
- `check_a2a_agent_health` validates the served `AgentCard` (name + at least one `supportedInterfaces` entry) instead of a top-level `url` key. Artifact fingerprints use SHA-256.
- Descriptions are truncated on a character boundary; the A2A server's CORS comes from `cors_allowed_origins` (permissive CORS and the CWD `web/dist` fallback are gone).
- Agent-card `securitySchemes` / `security` are read from the typed config; `services::registry::security::convert_json_security_to_struct` is removed. A malformed block is a config load error rather than a warning that drops the schemes.

- Agent-card `securitySchemes` / `security` are read from the typed config; `services::registry::security::convert_json_security_to_struct` is removed. A malformed block is a config load error rather than a warning that drops the schemes.
- Registry, JWT and tool-provider seams use `AgentName`, `UserId` and `McpServerId` where strings were accepted.
- `PersistOutcome::record_undelivered_broadcasts` is called by both persistence consumers; the persistence step no longer logs undelivered artifact broadcasts itself.

### Removed

- Dead surface: `models::web` (`CreateAgentRequest`, `UpdateAgentRequest`, `AgentDiscovery*`, `ListAgentsQuery`), `services::mcp::{task_helper, tool_result_handler}`, `PersistenceService`, `ConversationService`, `SkillInjector`, `build_multiturn_task` / `build_mock_task` / `build_submitted_task`, `execute_tools_sequentially` (use `execute_tools`), `validate_agent_token`, `get_user_context`, `services::shared::{auth, config, resilience, slug}`, `services::external_integrations` and `models::external_integrations`, `ServiceStatusParams`, `errors::classify_database_error`, `monitor::{check_agent_health, check_agent_responsiveness}`, `ExecutionStepRepository::mcp_execution_id_exists`.

## [0.52.0] - 2026-09-14

### Breaking

- `SkillInjector` resolves a skill through the injected `ManagedSkillResolver` first: a published managed skill replaces the disk copy, a managed key that is withheld is `AgentServiceError::SkillWithheld` and a resolver failure is `AgentServiceError::SkillSource` — there is no fallback to the disk copy of a managed key. `A2ARepositories::with_managed_skill_resolver` / `managed_skill_resolver()` carry the seam; `A2ARepositories::db_pool()` is removed.

### Changed

- `ContextRepository::ensure_context` returns `NotFound` when the scoped upsert touches no row — a context id owned by another user is never adopted.

## [0.51.0] - 2026-09-11

### Removed

- The A2A push-notification config surface: the `tasks/pushNotificationConfig/{set,get,list,delete}` handlers and their `A2aRequestParams` variants, `PushNotificationConfig`, `TaskPushNotificationConfig`, the `*TaskPushNotificationConfig{Request,Response,Params}` types, `PushNotificationNotSupportedError`, `PushNotificationConfigRepository` and its `push_notification_configs` field on the repository set, `MessageSendConfiguration.push_notification_config`, `TaskResubscriptionRequest.config`, and the `task_push_notification_configs` schema. Migration `011_drop_task_push_notification_configs` drops the table. The configs were stored but never delivered; the four methods now answer method-not-found and a `pushNotificationConfig` on `message/send` or `message/stream` is ignored.

## [0.50.0] - 2026-09-10

### Fixed

- `tasks/pushNotificationConfig/set` validates the callback URL through the shared SSRF guard and answers JSON-RPC `-32602` instead of storing it. The URL is chosen by whoever calls the A2A server, and the stored config is what webhook delivery later posts to.
- Webhook delivery uses a guarded outbound client, so a destination whose hostname resolves into a blocked range is refused at connect time and on every redirect hop. `WebhookService::http_client` is optional: a client that cannot be built disables delivery with an error, rather than falling back to an unguarded `Client::new()` as it did before.

## [0.48.0] - 2026-09-08

### Removed

- The hidden `test_api` module; the message-handler, persistence and stream-processor helpers are public in their own modules.

## [0.47.0] - 2026-09-06

### Fixed

- **Security:** admin provisioning validates the address it is handed. `get_or_create_admin` looked up, provisioned and assigned the `admin` role on whatever string it received, so a non-address literal created a user with that address and made it an admin — and this is the path that mints admin-tier session tokens. It validates through `Email::try_new` first, the same validator the CLI already applies to `--admin-email`.

### Removed

- `resolve_context_id`'s empty-context branch and the session lookup behind it. `ContextId` is UUID-validated on every construction path, so the branch could never execute.
- `monitor_all_agents`' second dead-pid re-check. It sources rows from `list_all_agents`, which calls `get_status`, which already downgrades a dead pid to `Failed`, so a dead pid always arrives on the `Failed` arm.

## [0.44.0] - 2026-09-02

### Changed

- Task sequence numbers are allocated under a row lock, so two replicas appending to the same task can no longer mint the same number.
- Agent lookups that gate access read the primary rather than a read replica, which was returning a stale row for a moment after every write.

## [0.43.0] - 2026-09-01

### Fixed

- Agent subprocesses are told whether they are on the deployment host through the portable marker rather than through `FLY_APP_NAME` alone. A deployed non-Fly host answered the question wrongly and tried to route commands to the machine already running them.

## [0.30.1] - 2026-08-07

### Fixed

- Planned-strategy tool execution preserves the tool result's `_meta` when rebuilding the wire result, so the artifact transformer can read `_meta["io.systemprompt/execution"]` instead of failing every planned tool call with a missing-field error. `ToolExecutorTrait::execute_tool` now returns a `ToolOutcome` carrying the structured output and the wire meta.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `parse_tool_response` and `McpToA2aTransformer::transform_from_json` are removed. `parse_wire_result` takes the whole `CallToolResult`, reading the artifact payload from `structuredContent` and provenance from `_meta["io.systemprompt/execution"]`. Migrate by passing the tool result instead of its `structured_content` field.

## [0.29.0] - 2026-08-05

### Breaking

- **Breaking:** `TaskRepository::new` and `A2ARepositories::new` take a `DynSessionUsageCounters`, and `AgentState::new` takes the constructed `TaskRepository`. Session task/message counters are injected through the `systemprompt-traits` seam and the dependency on `systemprompt-analytics` is removed; construct repositories at the composition root (`AppContext::session_usage()`) and pass them down.

## [0.26.0] - 2026-07-28

### Changed

- The artifact transformer no longer synthesizes `rendering_hints` for chart and dashboard artifacts from `x-chart-hints`/`x-dashboard-hints` schema blocks. Chart and dashboard presentation travels in the artifact payload itself, and the renderers stopped reading the hints. Table, form, and presentation-card hints are unchanged.

## [0.25.0] - 2026-07-27

### Fixed

- Agent subprocesses are spawned through `subprocess::spawn_supervised`, so the kernel `SIGTERM`s them if the supervisor dies. A `SIGKILL`ed or panicking parent previously left agents running on their ports until the next boot reclaimed them.

## [0.23.0] - 2026-07-24

### Removed

- The unused `user_session_analytics` views (migration `009_drop_session_analytics_views`). The canonical human-traffic views in `systemprompt-users` are the supported query surface.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.20.0] - 2026-07-15

### Breaking

- `ContextRepository::create_context` and `ContextProvider::create_context` take an additional `ContextKind` argument; pass `ContextKind::User` for ordinary conversation contexts.

### Added

- `ContextRepository::get_or_create_cli_context` returns one stable `cli_session` context per user/profile, re-pointing it at the caller's current session instead of minting a new row per invocation.
- Migration `008_add_user_contexts_kind` adds the `kind` column (backfilling existing `CLI Session - ` rows as `cli_session`).

### Fixed

- The per-session usage counters on `user_sessions` are now written: `TaskRepository` increments `task_count` on task creation and `message_count` for messages persisted by `update_task_and_save_messages`. The redundant, never-called `increment_ai_request_count` mutation is removed.

## [0.19.0] - 2026-07-02

### Breaking

- rmcp is upgraded to 2.x; the task-builder content helpers (`extract_text_from_content`, `content_to_json`) take `&[rmcp::model::ContentBlock]` in place of the removed `Content` type.
- The minimum supported Rust version is 1.94.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

### Changed

- Over-long functions were split into focused helpers to satisfy the workspace's 75-line function ceiling. No behavioural or API change.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

All notable changes to `systemprompt-agent` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Changed

- `AgentMetadataConfig.mcp_servers`, `AgentMetadataConfig.skills`, `DiskAgentConfig.mcp_servers`, `DiskAgentConfig.skills`, and `AgentRuntimeInfo.{skills,mcp_servers}` are now `PluginComponentRef { source, include, exclude }` instead of `Vec<String>`. Authoring YAML moves from `mcp_servers: [a, b]` to `mcp_servers: { include: [a, b] }`; the flat-list form is rejected at deserialisation. `AgentInfo::with_mcp_servers` and `AgentRegistry::get_mcp_servers` callers thread the `.include` list explicitly when projecting back to `Vec<String>`.
- `AgentCardConfig.skills` is deprecated. A2A `card.skills` is now derived at serve time by joining `agent.metadata.skills` against the on-disk `services/skills/` catalog. Authored values continue to deserialise (`#[serde(default, skip_serializing)]`) and emit a `tracing::warn!` at config-load time when non-empty. Validation no longer requires `card.skills[].id` to resolve on disk — only `metadata.skills` is checked.
- `a2a_server` processing helpers are now `pub` so the test crate can drive them directly.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Breaking
- Repository signatures across `context/` and `task/` take typed `&ContextId`, `&AgentId`, `&TaskId`, `&MessageId` parameters instead of raw `&str`. Callers must construct identifiers via `Id::new(s)` / `Id::try_new(s)?` rather than passing borrowed strings.

### Added
- A global semaphore bounds in-flight A2A SSE streams using the replica-level concurrency cap supplied by `app/runtime`, so a single replica can't exhaust file descriptors under fan-out.
- Typed notification + webhook path: `apply_notification_status` and `message_exists` consume typed identifiers end-to-end through the handler chain.

### Removed
- Dead `ToolProvider` trait and `AiServiceToolProvider`, which had no callers.

## [0.9.2] - 2026-05-14

### Changed
- Internal error sites converted from `anyhow::Error` to typed `AgentServiceError` / `RepositoryError` variants. No change to the public `AgentError` hierarchy.

## [0.4.3] - 2026-04-29

### Fixed
- Agent subprocesses now inherit `MANIFEST_SIGNING_SECRET_SEED` from the parent process and no longer regenerate the manifest signing seed on launch.

## [0.2.1] - 2026-04-16

### Fixed
- Schema migration `003_a2a_v1_task_states.sql` now updates legacy `'pending'` rows to `'TASK_STATE_PENDING'` and no longer relies on `BEGIN`/`COMMIT` blocks the statement parser ignored.
- Schema migration `004_ai_requests_task_fk.sql` wraps `ADD CONSTRAINT` in an `IF NOT EXISTS` guard so re-runs after a partial failure no longer crash startup.

## [0.2.0] - 2026-04-15

### Breaking
- **Breaking:** `ContextProviderService` now accepts `&UserId`, `&ContextId`, and `Option<&SessionId>`. Migrate by passing borrowed typed identifiers instead of owned strings.
- **Breaking:** `AgentOrchestrationDatabase::mark_failed` and `get_unresponsive_agents` no longer accept their unused parameters. Migrate by removing the `_reason` and `_max_failures` arguments at call sites, including `MonitorService::cleanup_unresponsive_agents`.
- **Breaking:** `should_require_oauth` in the A2A request validation path no longer takes a request argument. Migrate by removing the `&A2aJsonRpcRequest` argument at call sites.

## [0.1.23] - 2026-04-14

### Changed
- A2A request parsing and handler diagnostics now reference method names through the `systemprompt_models::a2a::methods` constants.

### Fixed
- `SendStreamingMessage` requests now open an SSE stream instead of falling through to the non-streaming branch after the A2A v1.0.0 method rename.

## [0.1.21] - 2026-04-02

### Added
- Agent subprocesses inherit `FLY_APP_NAME` from the parent process when set.

## [0.1.6] - 2026-03-20

### Changed
- The AI executor matches typed `StreamChunk::Text` and `StreamChunk::Usage` variants instead of comparing raw strings.

## [0.1.5] - 2026-02-19

### Added
- `Agent` domain model with `from_json_row()` deserialization, `AgentRow` SQLX row, and the `agents` table with JSONB card storage and indexes on `enabled`, `source`, and `name`.
- `AgentRepository` exposing `create`, `get_by_agent_id`, `get_by_name`, `list_all`, `list_enabled`, `update`, and `delete`.
- `AgentIngestionService` for scanning agent directories into the database and `AgentEntityService` as the business-logic wrapper above the repository.

## [0.1.4] - 2026-02-19

### Changed
- Added `server_type` column to the `services` table.

## [0.1.3] - 2026-02-18

### Changed
- `SkillIngestionService` now uses the shared `DiskSkillConfig` and `strip_frontmatter` helpers from `systemprompt-models`.
- The skill registry produces a `"{skill_id} skill"` fallback description in place of an empty string.

## [0.1.2] - 2026-02-17

### Removed
- **Breaking:** Removed the playbook domain (`Playbook`, `PlaybookRow`, `PlaybookMetadata`, `PlaybookRepository`, `PlaybookIngestionService`, `PlaybookService`, and the `agent_playbooks` table). Migrate by moving playbook content into skills and dropping any direct references to the playbook API; the `001_drop_playbooks` migration removes the table on upgrade.

## [0.1.1] - 2026-02-03

### Changed
- `PlaybookIngestionService` scans nested playbook directories without a depth limit and joins path segments with underscores in the generated playbook id.

## [0.1.0] - 2026-02-02

### Changed
- First stable release aligned to workspace version 0.1.0.

## [0.0.13] - 2026-01-26

### Added
- `Playbook` domain type with `PlaybookRow` and `PlaybookMetadata`, backed by `PlaybookRepository` (CRUD plus category filtering), `PlaybookIngestionService` (markdown + YAML frontmatter), `PlaybookService`, and the `agent_playbooks` table.

## [0.0.12] - 2026-01-26

### Fixed
- MCP tool calls with an invalid or stale `context_id` now auto-create a replacement context instead of failing with `Context validation failed`.

## [0.0.11] - 2026-01-26

### Changed
- The A2A request handler forwards the JWT provider into OAuth validation.

### Fixed
- `ArtifactBuilder::build_artifacts()` filters null JSON values so tools returning `Some(Value::Null)` no longer error.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure for the agent schema.

### Fixed
- Schema validation now accepts VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Each domain crate owns its SQL schemas via the `Extension` trait; the centralized loader has been removed.

### Fixed
- `include_str!` paths now resolve inside the crate, allowing the crate to build standalone from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
