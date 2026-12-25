# Changelog

## [0.91.0] - 2026-12-25

### Breaking

- `UserSubjectDirectory::new` takes the role catalogue as `Vec<SubjectValue>`.

### Added

- The `documents_subjects` MCP tool finds roles and dimension values to share with; `subjects_search_view` is the view behind it.
- A catalogue role is listed with the display name its extension declares.

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Breaking

- `RecallSeams` gains `subject_providers` and `RecallSeams::discover` takes it. Migrate a struct literal by adding the field and a `discover` call by passing the context's `subject_providers()`.

### Added

- `FolderProjectMembership` and `NamedProjectMembership` answer project membership for brain recall.

### Changed

- The token signing key is a `TokenSigningKey` (RSA or Ed25519); trace reads rebuild a request's messages through `ai_request_history()`.

## [0.88.0] - 2026-11-30

### Breaking

- `DataPlane` gains `mcp_event_repository`. Migrate a struct literal by adding the field.

### Added

- `AppContext::mcp_event_repository()` and `HostContext::mcp_event_repository()`; an extension's context carries `McpEventRepository` in its dependencies.
- `AccountLiveness`, the `CallerLiveness` the toolset host uses.
- The `demo-events` toolset: a `tick` event once a minute.

## [0.86.1] - 2026-11-23

### Fixed

- The `brain` toolset id is compiled only with the `brain` feature, so a build without the feature no longer fails `-D warnings` on dead code.

## [0.86.0] - 2026-11-23

### Added

- The `brain` MCP toolset (with the `brain` feature): a managed MCP server that lists it offers the agent brain tools (search, propose, dispute, why, recall preview, guide), never the governing ones; with the brain off it is skipped and the server still boots. `HostContext::brain()` returns the host's brain handle, and `brain::mcp::INSTRUCTIONS` is public.
- The refusal parity table covers the external-sharing errors (`ExternalSharingRefused`, `LinkPassword`).

## [0.84.0] - 2026-11-20

### Breaking

- The documents MCP inputs `CreateInput`, `CopyInput` and `ProposalsInput` gain `context_id`, and `RevisionAttributionItem` gains `agent_name`, `client_id` and `context_name`. Migrate a struct literal by setting the new fields to `None`.
- `documents::mcp::ListScopeInput` gains `Context` and `ListInput` gains `context_id`. Migrate an exhaustive match by adding the arm and a struct literal by setting `context_id: None`.
- `DocumentsRuntimeParts` and `documents::mcp::DocumentsMcpConfig` gain `contexts`, `RefusalCode` gains `UnknownContext`, and `views::comments_view` takes a `&dyn ContextDirectory`. Migrate by passing `DocumentsRuntime::contexts()` and adding the match arm.
- `CommentAction` gains `Reopen`, and `CommentItem` gains `reopened_at` and `reopened_by`. Migrate an exhaustive match by adding the arm and a struct literal by setting both fields.
- `CommentAnchorItem` and `documents::mcp::CommentInput` gain `cells: Option<CellRange>`. Migrate a struct literal by setting `cells: None`.

### Added

- `documents_list {scope: "context", context_id?}` lists what a conversation of the caller's touched; `context_id` defaults to the calling conversation, and one the caller does not own is `unknown_context`. The `documents` guide topic names the scope.
- `documents_comment {action: create, node: <sheet node>, cells: "B2:D9"}` anchors a comment to a cell range on a spreadsheet; listings answer `anchor.cells`, and the `comments` guide topic describes it.
- `documents_comment {action: reopen, document_id, comment_id}` reopens a resolved comment; the `comments` guide topic names it and the `agent`-attention self-mention hand-off.
- `EditInput::content_blob_ref`: `documents_edit` replaces the whole file from an uploaded blob in place of `ops` (exclusive with it; neither or both is `invalid_params`).
- `documents::mcp::{FolderHandler, FolderInput, FolderAction, ImportHandler, ImportInput}`: the `documents_folder` and `documents_import` tools; `TOOL_NAMES` lists them (21 tools, 20 without `notifications`).
- `documents::attribution`: the conversation a document write is attributed to, refused as `unknown_context` unless the caller owns it or it is the caller's session-derived context, and the owner-only context names. The document write tools take an optional `context_id`, `documents_import` a `message`, and history and comment items carry the agent, client and context.
- `documents::actor::caller_actor` treats a UI session like a browser session: the person, unless it carries a purpose, a delegation chain or a non-interactive claim.

### Fixed

- `documents_people` finds people by several words in any order, ignoring accents (`andres molina` finds «Andrés Molina Gálvez»); its description says so.
- `DocumentsError::FolderNameTaken` and `AgentRefusal::WholesaleReplace` map to the `name_taken` and `agent_forbidden` refusals.
- A documents MCP call naming a blob that did not pass its format's content check is refused as `invalid_params`, not `integrity_mismatch`.

## [0.82.0] - 2026-11-16

### Breaking

- `ConfigPlane` gains the `build` field, and `documents::links::LinkRefusal` gains `Unavailable`. Migrate by setting `build` (usually `BuildIdentity::core()`) and adding the match arm.

### Added

- `AppContextBuilder::with_build_identity` and `AppContext::build_identity` carry the embedding binary's `BuildIdentity`.

### Fixed

- A link issuer reports an unreachable link endpoint or the status it returned (`LinkIssueError::tool_message`).

## [0.81.0] - 2026-11-12

### Breaking

- A managed MCP server boots a least-privilege `HostContext` from its spawn environment: `ToolsetFactory.build` is `fn(&HostContext, &McpServerId)`, `mcp_host::{serve, serve_on, build_server}` take a `HostContext`, `DocumentsMcpTools::from_context` and `IssuesMcpTools::from_context` are replaced by `from_host`, and `DocumentsMcpConfig.{tokens, api_external_url}` are replaced by `links`. Migrate by booting each MCP binary with `HostContext::from_process_env()`.
- A spawned agent boots `AgentHost` on `HostContext` and holds no signing key, token authority, pepper or manifest seed. Migrate by booting a custom agent binary with `AgentHost::from_process_env()`.
- `NotificationsServiceParts` and `NotificationsInputs` gain `escalation: EscalationDelivery`. Migrate by setting `EscalationDelivery::InProcess` where the consumer runs every seam.
- A Git source credential resolves only `GIT_SOURCE__<HOST>__<LABEL>`. Migrate with `admin config secret migrate-git-credentials --apply`.

### Added

- `storage::WorkloadIdentityTokens`: Cloud Storage and Vertex AI authenticate as the runtime's Google workload identity.
- MCP servers obtain signed document links from the API through the link issuer.

## [0.79.0] - 2026-11-05

### Breaking

- **Breaking:** `RecallSeams` gains `rerankers`. Migrate struct literals by adding the field.

### Added

- `documents::views::{proposal_changes, ProposalChange, ProposalChangeKind}`: a proposal's touched blocks with their text before and after.
- The document MCP surface lists `move_shape`, `resize_shape` and `delete_shape`, and the agent guide describes them.
- The runtime wires discovered brain rerankers into recall.

## [0.78.0] - 2026-11-04

### Breaking

- **Breaking:** `brain::mcp::RecallPreviewInput` gains `as_of`. Migrate struct literals by adding `as_of: None`.

### Added

- `AppContext::brain_consolidation_model` and `AppContext::brain_sink`, read by the scheduler's job context; `BrainHandle::consolidation_model`, attached when the consumer starts.
- `brain_recall_preview` accepts `as_of`.
- The role audience resolver implements `NotificationAudienceResolver::held`, answering the user's roles, or none for an inactive or unknown user. A failed read answers `None`, which keeps recall's per-fact check.

### Changed

- The brain builder passes `brain.recall.working_set` to `BrainRecallStore` and attaches the store as the recall's `FactLoader`.

### Fixed

- `BrainError::InvalidFields` maps to the `invalid_input` refusal over MCP.

## [0.77.0] - 2026-11-01

### Breaking

- **Breaking:** `Subsystems` gains `brain: Option<Arc<BrainHandle>>` with the `brain` feature. Migrate struct literals by adding `brain: None` or the composed handle.
- **Breaking:** `DocumentsRuntimeParts` gains `brain`. Migrate struct literals by passing `brain_sink`.
- **Breaking:** `RefusalCode` gains `NameTaken`, answered with `409`. Migrate exhaustive matches by adding the variant.
- **Breaking:** `DocumentsMcpTools::list_resources` and `read_resource`, `ExportOutput::ui_resource`, `documents::mcp::preview_resource`, `preview_resource_list`, `preview_resource_uri`, `preview_template`, `preview_tool_meta`, `read_preview_resource` and `PREVIEW_RESOURCE_NAME` are removed. Migrate by dropping the calls.

### Added

- The `brain` feature: `BrainCore` and `BrainHandle` (repositories, sink, service, recall and the capture consumer with proposal replay), `brain_sink`, `DocumentSourceAccess` and `DocumentSourceContent`, and the brain MCP tools (`BrainMcpTools`).

## [0.76.0] - 2026-10-29

### Breaking

- **Breaking:** `DocumentsRuntimeParts` gains `notifications: DynNotificationSink`, `Subsystems` gains `notifications: Arc<NotificationsHandle>`, and `DocumentsMcpConfig` gains `notifications: Arc<NotificationsService>`. Migrate struct literals by passing the context's handle.
- **Breaking:** `UserSubjectDirectory::new` takes a third argument, `systemprompt_runtime::documents::ExtensionAudiences`. Migrate by passing `ExtensionAudiences::default()` or the audiences discovered for the context.

### Added

- The `notifications` feature: `AppContext::notifications`, the notifications module, the outbox consumer, the `documents_inbox` MCP tool and `NotificationsUnavailableSink` for builds without it.
- Issue reports: `IssueService` wiring and the `IssuesMcpTools` library (`report_issue`, `issue_attachment`, `issues_list`, `issue_status`) for an install's own MCP server.
- The documents MCP server files the agent's own presence (`agent`) and places its caret on the first block it wrote.

### Fixed

- A signed download link carries no permissions.
- Refusals: a broad rewrite needs the `broad_rewrite` capability; `set_text` or `set_html` with a `node` is refused; `documents_read` lists a one-paragraph table cell once; `documents_guide` carries its text in structured content as `guide`.
- The agent-run listener reconnect delay is jittered.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `DocumentsRuntimeParts` gains `unscoped_actor: Option<DocumentActor>`, `DocumentsMcpConfig` gains `uploads`, `CreateInput` gains `content`, `ShareInput` gains `message`, `CommentInput` gains `mentions`, `CommentAction` gains `Edit` and `Delete`, and `RestoreHandler` is `UntrashHandler`. Migrate struct literals, exhaustive matches and imports.
- **Breaking:** `RefusalCode` and `Refusal` move from `documents::mcp` to `documents::refusal`; `RefusalCode` gains `Trashed`, `FolderNotEmpty`, `ProposalClosed`, `UnknownSubject`, `TooLarge`, `IntegrityMismatch`, `OpIdMismatch`, `SelfReview`, `AccessRequestOpen`, `AccessRequestNotNeeded` and `AccessRequestClosed`, and `Refusal` gains `head_content_sha256`, `base_revision` and `existing_level`. A trashed document refuses `trashed` instead of `not_found`. Migrate imports, matches and struct literals.
- **Breaking:** the read views, `ReadInput`, `ReadView`, `NodeRange`, `ReadOutput`, `EditOutput`, the comment and access outputs and the hashline helpers move from `documents::mcp` to `documents::views`, and the download-link helpers to `documents::download`. Migrate imports.
- **Breaking:** `documents_restore_document` is `documents_untrash`. Migrate tool lists.
- **Breaking:** `documents_history` items serialise `author`, `actor` and `at`. Migrate clients reading `author_user_id`, `actor_kind` or `created_at`.
- **Breaking:** `DocumentsRuntimeParts` gains `directory: Arc<dyn SubjectDirectory>` and `background_tasks`; with the `collab` feature the runtime builds the one `CollabService` and starts its timer. Migrate struct literals and read the service from `DocumentsRuntime::collab`.
- **Breaking:** `DownloadTarget` gains `rendition: Rendition`. Migrate struct literals by adding `rendition: Rendition::Native`.
- **Breaking:** `AccessOutput` carries `document_id` and `folder_id` as options plus `history` and `requests`, `GrantItem` gains `inherited_from`, and `documents_access` takes `AccessInput { document_id, history }`.

### Added

- `UserSubjectDirectory`, resolving grant subjects to users.
- `documents_create` takes `content: {model} | {markdown}`; `documents_read` gains `view: model`; new ops `set_paragraph`, `insert_block`, `update_table`, `set_section`, `set_style` and `apply_theme`; the `documents_upload` tool.
- `documents_export {format: pdf, as: url}` returns a signed download link for every format; `Rendition`, `DOWNLOAD_FORMAT_QUERY` and `DOWNLOAD_FORMAT_PDF`.
- The documents tools run as an agent actor (`act_as`) with the agent's name from the credential.

### Changed

- `documents_edit` acknowledgements render from the projection the commit returns instead of reading the head again.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `Subsystems` gains `documents: Arc<DocumentsRuntime>`. Migrate code that builds `Subsystems` by hand (`AppContext::from_parts`) by passing `DocumentsRuntime::new(DocumentsRuntimeParts { .. })`.

### Added

- `AppContext::documents()` holds the document store built once at composition (`DocumentsRuntime`), and `AppContext::document_repositories()` exposes its repositories.
- `documents::mcp::DocumentsMcpTools`, the tool set an extension's MCP server composes: `documents_list`, `documents_search`, `documents_create`, `documents_read`, `documents_edit`, `documents_history`, `documents_share`, `documents_export`, `documents_guide`, `documents_comment`, `documents_access`, `documents_copy`, `documents_update`, `documents_trash`, `documents_restore_document` and `documents_proposals`, plus the `ui://<server>/document-preview` app resource. `from_context` fails, naming the switch, while `files.documents.enabled` is off.
- Document tool results are terse and sent once; a refusal is a tool result with `isError: true` carrying a stable `code` and the typed detail. Writes take an `op_id` (a repeat answers the stored acknowledgement with `replayed: true`), and revisions record the request's session, context, trace and task and the user the agent acted for.
- An extension's `Dependencies` carry `Arc<DocumentService>` while `files.documents.enabled` is on.

## [0.73.0] - 2026-10-25

### Breaking

- `AppContextBuilder::with_database_url` connects to a given database instead of the profile's, dropping the profile's write and session URLs.
- `AppContext::governance()` returns the current engine from a `ConfigWatch`; `governance_arc()` is removed; `governance_watch()` and `load_governance()` are new.
- `builder::core_layer::discover_vertex_models(&mut CatalogDocument)` replaces the `ProviderRegistry` argument; the runtime's `AiService` is built from `ServicesBootstrap::catalog()`.
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.
- `SchedulerError::UnknownRetentionTable` is removed and `SchedulerError` gains `Logging(LoggingError)` and `Mcp(McpDomainError)`; `RuntimeError` gains `SubjectSource(AlreadyBound)` and `AtRest(AtRestCipherError)`; `AuthzError` gains `Rules(RulesProblems)` and `Canonical(serde_json::Error)`. Exhaustive matches need an arm. `RoleDirectory` gains the required `async fn roles_of(&self, user: &UserId) -> Result<Vec<String>, AuthzError>`. Migrate by adding the arms and implementing `roles_of` on every registered role directory.

## [0.71.0] - 2026-10-21

### Changed

- **Breaking:** `config_planes` moved to `systemprompt-provider-contracts`; `ConfigPlaneSet` and `EffectiveAuthority` are re-exported from there, and `ConfigPlaneSet::ensure_db_writable` and `is_file_managed` are removed in favour of `ConfigPlaneSet::writer`.
- **Breaking:** `DataPlane` gains `coordination` (`CoordinationRepositories`); `AiRequestListItem` and its list row gain `billing_source`, and `trace_id` decodes as `TraceId`.
- **Breaking:** governance types are imported from `systemprompt-governance`, and the governance engine is built with the rate-window repository.
- The extension context serves instance liveness, leases, advisory locks, custom secrets and the config plane set.

## [0.70.0] - 2026-10-18

### Added

- `AppContext::cache_epochs()` exposes the injected `CacheEpochs` handle.
- Config planes registered through `Extension::config_planes()` are assembled into a `ConfigPlaneSet` and reconciled at boot under the cluster-wide `config_reconcile` lock.
- Schema currency reports `ahead` for a database a newer release has migrated, and `breaking` once a newer `@compat: breaking` migration is applied.
- `storage.backend: s3` is wired into the file-storage backend.

### Changed

- The governance engine loads from the active composed services root.

## [0.66.0] - 2026-10-13

### Changed

- **Trace list and log summary read stored facts.** `list_traces` reads `trace_facts` (a `since` keeps traces whose last activity is in the window; a tool filter matches the stored tool names) and the log summary reads `log_rollup_hourly` (a `since` selects whole UTC hours) instead of aggregating the ledgers on every call.

## [0.65.0] - 2026-10-09

### Fixed

- A migration run in-process (`migrate_on_boot`) calls `systemprompt_database::mark_schema_changed`, so pooled connections opened before it are closed on their next acquire and no stale plan hits SQLSTATE 0A000.
- The pool is built with the profile's `database.pool.statement_cache_capacity` (default 100).

## [0.63.0] - 2026-10-07

### Breaking

- Background work is owned: `AppContext::background_tasks()` and `AppContextBuilder::with_background_tasks` expose the `systemprompt_traits::BackgroundTasks` tracker, and the event relay is a value carried by `AppContext::event_router()`.
- `ensure_state_dirs_writable` is called with `AppPaths::writable_roots(role, services_cache)`; `GitSourceOrchestrator::new` takes the scratch root.
- `discover_models` is renamed `discover_vertex_models`. Migrate by renaming the call.
- `owner_reassignments(&DbPool)` builds the `OwnerReassignment` set that `UserService::merge_users` requires; `AppContext` wires it in. `AppContext::tool_call_intents()` returns the `ToolCallIntentClaims` the MCP executor takes.
- Trace queries move into `TraceRepository`; `TraceQueryService::new` and `AiTraceService::new` take it.
- Extension ids are `ExtensionId`; `RuntimeError::Config` wraps the renamed `GlobalConfigError`; manifest, profile and config types are imported from `systemprompt-manifest`; re-export aliases that renamed an item are removed.

### Added

- Schema-currency check: `assert_schema_current`, `AppContextBuilder::with_schema_verification` and `RuntimeError::SchemaBehind`. With `database.migrate_on_boot: false` (or `serve --skip-migrate`) the context refuses to build when an extension is not installed, a migration is pending or a checksum drifted, naming each.
- The file storage backend is built from the profile, including the Google Cloud Storage backend (`storage.backend: gcs`).

### Changed

- The boot probe covers every writable root for the node's role and names each unwritable directory.
- Services reconcile errors are propagated without being logged first; startup validation warnings keep `--json` stdout a single artifact.

## [0.60.0] - 2026-09-23

### Breaking

- **Breaking:** the `reporting` module is removed (`spawn`, `process_pending`, `initialize`, `rebuild`, `status`, `RebuildOutcome`, `ReportingStatus`, `SnapshotWakeup`), and with it `AppContext::{feedback_facts_repository, feedback_snapshots_repository, snapshot_wakeup}` and the matching `DataPlane`/`Subsystems` fields. There is no reporting worker and no baseline rebuild at boot.
- **Breaking:** `managed::capture_authoring_input`, `managed::inventory::prepare_baselines` and `GitSourceOrchestrator::verify` are removed; they had no caller once the managed HTTP admin routes went. `GitSourceOrchestrator::synchronize` and `OrchestrationError` stay; `OrchestrationError::Source` now reads "Source operation failed".

## [0.59.1] - 2026-09-23

### Fixed

- The reporting drain names the cause of a poisoned fact. It logged the error
  and returned only a count and an outbox id, so in a context without a tracing
  subscriber the failure read as `1 reporting fact(s) left pending` and nothing
  more. The first poisoned fact's cause is now part of the returned error.

## [0.59.0] - 2026-09-22

### Breaking

- **Breaking:** `AppContext::build()` no longer builds the analytics reporting baseline; `reporting::spawn` (the server's reporting task) builds it in the background and then drains, so a large upgraded database boots and serves while the baseline is paged in. `reporting::initialize` returns `RebuildOutcome` (`Rebuilt`, `AlreadyInitialized`, `InProgressElsewhere`) and, like `rebuild`, runs the phased rebuild synchronously for tests and the CLI.

### Added

- `AppContext::session_store()` beside `session_usage()`: the gateway needs `SessionStore::increment_ai_usage`, which the narrowed `SessionUsageCounters` view does not expose. The underlying owner already returns `DynSessionStore`, so no second repository is constructed.

### Changed

- Reporting retention is a profile default rather than an operator's memory: the `retention:` block carries every window and `database_cleanup` enforces all of them in batches under a per-run time budget.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** `AppContext` owns the process's `AiService` and `ArtifactIngest`: `ai_service()` / `ai_service_arc()` return `Option<Arc<AiService>>` (assembled at boot from the services catalog, `None` with a warning when no default provider is usable) and `artifact_ingest()` / `artifact_ingest_arc()` return the one tool-result ingest path (`context::services`). Every extension router receives `Extension<Option<Arc<AiService>>>`, `Extension<Arc<ArtifactIngest>>` and `Extension<ServicesRefresh>` beside the governance engine.
- **Breaking:** `ActiveServicesRoot.base` is propagated through the loader bootstrap; the composed root binds the profile services path it is layered on.

### Added

- `trace`: `AiRequestListItem` / `AiRequestDetail` and the tool-call read model carry `finish_reason`.
- `startup_validation::mcp_validator` checks each server by type: an `external` server must declare none of `binary` / `package` / `port`, an internal one must declare `binary` and `port`; port uniqueness is checked over internal servers only.

## [0.54.0] - 2026-09-16

### Removed

- **Breaking:** `optimization` is `managed`: `managed::{OrchestrationError, capture_authoring_input, git_sources::GitSourceOrchestrator, inventory}`. `SkillOptimizationOrchestrator`, `EvaluationEvidence`, `SourceAcceptance`, `holdout`, `OptimizationError::{Evaluation, Bundle, Json}` and `AppContext::evaluation_repositories` / `DataPlane::evaluation_repositories` are removed.

### Added

- **Breaking:** `services_reconcile::reconcile_fetched_services` returns `ReconcileOutcome::{Projected, NothingPending}` instead of `()`, so a caller can report whether an authz projection actually ran.
- `AiRequestListItem::client_attestation`; `AiRequestDetail::{client_kind, client_attestation, client_evidence}` with the new `AiRequestClientEvidence` read model.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `Subsystems.event_bridge` holds an `EventBridgeHandle` instead of a `JoinHandle`; shutdown cancels and joins it.
- **Breaking:** `HoldoutConfirmationTarget::id` is `EvalHoldoutProposalId`. Migrate by constructing it with `EvalHoldoutProposalId::try_new`.
- **Breaking:** `TraceQueryService::list_audit_messages` / `list_audit_tool_calls` take an `AuditPage` (`AuditPage::ALL` for the previous behaviour).
- **Breaking:** `SkillOptimizationOrchestrator::new(managed, evaluations)` drops the separate `RevisionRepository` argument and reads revisions from `EvaluationRepositories::revisions`. Migrate by removing the third argument.

### Added

- `Subsystems.publish_guard` / `AppContext::publish_guard()`: the inventory publish memo shared by the scheduled refresh and the manual route, previously a process static. `Subsystems.snapshot_wakeup` / `AppContext::snapshot_wakeup()` (`reporting::SnapshotWakeup`): the `feedback_snapshots` listener relay, spawned on first subscription and joined by `shutdown()`.
- `RuntimeError::Evaluation`; the composition root builds `EvaluationSeams` from the AI request repository, the users session provider and the managed repository and constructs the evaluation repositories on the write pool.
- `Plugins::marketplace_cache` / `AppContext::marketplace_cache()`: the owned marketplace catalogue and bundle cache, built once per context.
- `AppContext::schema_install()` exposes the `SchemaInstallReport` of the boot's schema installation (`Subsystems.schema_install`), so `/health/detail` can surface declared foreign keys an established database could not create.
- `trace` module: `TraceQueryService`, `AiTraceService`, their result types and `TraceError` (moved from `systemprompt_logging::trace`); the crate now carries its own `.sqlx` cache.
- `AppContext::governance()` / `governance_arc()`; `Subsystems.governance` carries the engine built once from the profile's services root.
- `OptimizationError::Bundle(RevisionBundleError)` for a candidate bundle that fails verification.
- `reporting` module: `spawn` (the owned projection worker: 256 deliveries per pass, once per second, a full pass reschedules immediately), `initialize` (installs owner capture contracts and builds the baseline when none exists), `rebuild`, `process_pending` and `status`; the builder initialises reporting at boot.
- `optimization` module: cross-domain source verification and evaluation attestation (`candidate`, `capture`, `diagnostics`, `holdout`, `inventory`, `iteration`) and `GitSourceOrchestrator` (`git_sources`), the application-owned credential resolution for Git import, sync and verification.
- `AppContext::feedback_facts_repository()` and `feedback_snapshots_repository()`; the repository accessors live in `context::repositories`; `AppContext::analytics_repositories()` is built with the users session store, the logging event store and the content catalog stats.
- `trace::RequestCursor` and `AiRequestFilter::{with_until, with_before}` for keyset paging of request logs; `TraceQueryService::{count_audit_messages, count_audit_tool_calls}` and `AuditPage` on the two audit list queries.
- `optimization::EvaluationEvidence`: the facts an evaluation attestation commits to, with `digest()` hashing them as canonical JSON (RFC 8785) so field order never changes the attested digest.
- `trace::RequestCursor` (`FromStr`; a malformed value is a `RequestCursorError`) and `AiRequestFilter::{with_until, with_before}` for keyset paging of request logs; `TraceQueryService::{count_audit_messages, count_audit_tool_calls}` and `AuditPage` on the two audit list queries.

### Changed

- `AppContext` and `DatabaseContext` connect through `Database::connect`; the profile `database_type` string is no longer consulted.
- The optimization iteration compares the campaign's typed `CampaignStatus`.
- The composition root builds `A2ARepositories` with `A2aDependencies` (managed-skill resolver and the mcp `ToolUsageRepository` as the tool-execution lookup) and adopts the legacy context through `ensure_legacy_context`.

### Fixed

- A configured-inventory load failure, an invalid dependency verification request and an unavailable secrets store carry their cause in the `OptimizationError::Source` message and are logged.
- The reporting projection worker claims through `OutboxConsumer` instead of a `DurableOutbox` stamped with a fabricated instance id.
- `AppContext` construction fails when the governance audit sink cannot obtain the write pool instead of silently installing a null audit sink.

- Boot no longer fails with `Context … not found for user` after the system admin changes: the legacy context (`ContextId::legacy()`) is re-homed onto the current admin through `ensure_system_context` instead of the user-scoped `ensure_context`.
- Core initialisation resolves the secrets store once and fails when it is unavailable, instead of resolving every services-bundle source credential to `None`.
- `reporting::rebuild` / `initialize` retry a transaction Postgres aborted as a deadlock or serialization failure (SQLSTATE 40P01 / 40001) up to four times with backoff; the rebuild holds `SHARE` locks on every source table and a concurrent writer could otherwise abort it.

## [0.52.0] - 2026-09-14

### Added

- `AppContext::managed_repository()` and `AppContext::evaluation_repositories()` expose the managed-resource and experiment repository bundles built once in the data plane; the A2A repository bundle is composed with the managed skill resolver so agents resolve managed skills through the shared `ManagedSkillResolver` seam.

## [0.51.0] - 2026-09-11

### Added

- `discover_models` (`builder::core_layer::discover_vertex_models`) augments the provider registry at boot from each upstream's live listing, given the secrets and a per-listing budget; which providers are discoverable is decided by the loader's catalog sources from the credential their secret parses into. The pass is fail-open: a provider no source recognises or a missing or unusable credential leaves the YAML catalog exactly as authored. It is exposed so the CLI runner can install the registry through it for `infra services serve|start`.

## [0.50.0] - 2026-09-10

### Added

- `ShutdownRequest` on `AppContext`, with `AppContext::request_restart`, lets a request handler ask the process to shut down cleanly so a supervisor brings it back. It is how an admin services refresh rolls onto a new composition.
- `services_reconcile` projects a freshly fetched composition into the authz tables once at boot, one pass per configured source in profile order, each carrying that source's name and an `IngestScope` built from what its manifest claims. An instance that swapped in a new composition and failed to reconcile is refused a boot rather than serving the old grants against the new catalog.

### Changed

- The core builder resolves the services root through `ServicesSourceBootstrap` before deriving `AppPaths`, so every path follows the composed tree when bundle sources are configured.

## [0.48.0] - 2026-09-08

### Changed

- `AppContextBuilder` initialises the global `GovernanceEngine` while it builds the context, so a deployment whose governance rules do not load fails at boot rather than on the first decision. `RuntimeError` gained a transparent `Governance` variant carrying `GovernanceEngineError`.

## [0.45.0] - 2026-09-03

### Removed

- `create_request_span`. Its only caller built the span and dropped it without entering it, so the fields it recorded never reached a log line. Migrate by opening the span at the HTTP boundary with `systemprompt_api`'s context middleware.

## [0.44.0] - 2026-09-02

### Added

- `AppContext` resolves and carries the replica's `InstanceId`, and hands it to the MCP service registry, the event outbox and the scheduler so each of them can scope its rows to the node that owns them.
- A `FileStorage` accessor on the context, built once from the `storage:` profile section and injected wherever uploads and generated files are written.

### Changed

- The provider catalog and gateway routes are read from the services tree instead of the profile, so the context no longer reaches into `profile.providers` to build the registry.

## [0.41.0] - 2026-08-28

### Changed

- The authz bootstrap is handed the parent chain built from the services config, so a rule granted on a plugin cascades to the skills, agents and MCP servers that plugin owns. When the services config cannot be loaded the builder warns and resolves without the cascade rather than failing to start, which keeps a config fault from taking the process down but does mean a plugin-level grant stops reaching its children until it is fixed.

## [0.29.0] - 2026-08-05

### Added

- `AppContext::session_usage()` exposes the analytics session repository as a `DynSessionUsageCounters` for wiring domain repositories that bump per-session counters without a direct analytics dependency.

## [0.27.0] - 2026-07-29

### Breaking

- **Breaking:** `AppContext::load_geoip_database` returns `Result<Option<GeoIpReader>, RuntimeError>`. An explicitly configured `paths.geoip_database` that cannot be opened fails startup with `RuntimeError::GeoIpUnreadable` instead of degrading to a warning that left every session's country NULL; "not configured" keeps the warning-and-`None` behaviour.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.

### Changed

- Content-analytics assembly is extracted from `AppContextBuilder::build` into a focused helper; no public API or behavioural change.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

### Changed

- Database pool settings from the profile's `database.pool` block are validated and applied when the application context is built.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Changed

- Workspace version bump; no API changes in this crate.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Added
- Replica identity on `AppContext`, exposed to the API server (Prometheus `served_by` middleware) and the scheduler (advisory-lock keys).
- Stream-concurrency config: a global semaphore caps in-flight A2A SSE streams, bounding file-descriptor use under fan-out.

## [0.10.2] - 2026-05-15

### Changed

- Adapt to `ExtensionRegistry::discover()` returning `Result`: `AppContextBuilder::build` and startup extension validation now propagate or report `LoaderError` instead of consuming an infallible value.

## [0.9.2] - 2026-05-14

### Added
- `RuntimeError` and `RuntimeResult` for typed error handling across the runtime surface.
- `context_loaders` module exposing `load_geoip_database` and `load_content_config` helpers.
- `context_traits` module for context-facing trait surfaces.
- `with_marketplace_filter` on `AppContextBuilder` for marketplace ACL injection.

### Changed
- Move `AppContextBuilder` into its own `builder.rs` module.
- Split context resource loading out of `context.rs` into `context_loaders.rs`.

### Removed
- `installation` module and its `install_module` / `install_module_with_db` entry points; install flows now live in `systemprompt-database`.

## [0.1.21] - 2026-04-01

### Changed
- Move `AppContext` construction logic from `new_internal` into `AppContextBuilder::build`.
- Add `AppContextParts` to keep `AppContext::from_parts` within the argument-count limit.
- Initialize logging immediately after database pool creation so subsequent tracing events are persisted.
- Remove the redundant `init_logging` call from `serve.rs`.

## [0.1.18] - 2026-03-27

### Changed
- Upgrade to Rust 2024 edition.

## [0.1.10] - 2026-02-08

### Added
- `AppContext::content_routing` accessor returning `Option<Arc<dyn ContentRouting>>`.
- `RouteClassifier` integration with content routing for URL classification.

## [0.1.0] - 2026-02-02

### Changed
- First stable release at the unified workspace version.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.4] - 2026-01-23

### Added
- Export `FilesConfigValidator` from the startup validation module.

### Fixed
- Schema validation now handles VIEW-based schemas correctly.
- Wire in the migration system infrastructure.

## [0.0.2] - 2026-01-22

### Changed
- Each domain crate now owns its SQL schemas via the `Extension` trait.

### Removed
- Centralized module loaders from `systemprompt-loader`.

### Fixed
- Correct `include_str!` paths that pointed outside the crate directory.
- Ensure the crate compiles standalone when consumed from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
