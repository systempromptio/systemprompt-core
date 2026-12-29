# Changelog

## [Unreleased]

### Fixed

- `ArtifactPayloadRepository::payload_exists` and `find_payload` compare the `CHAR(64)` digest with `$1::bpchar`, so the lookup uses the primary key instead of scanning the table.
- `ArtifactIngest::ingest` returns the stored artifact with `created: false` when a concurrent ingest of the same execution saved first, instead of the unique violation on `idx_mcp_artifacts_execution`.

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.90.0] - 2026-12-17

### Breaking

- `SpawnEnvSpec` gains `profile_variables`. Migrate a struct literal by adding the field (`Profile::referenced_variables(path)?`, or `&[]`).

### Fixed

- A spawned MCP server inherits every environment variable its profile interpolates.
- A URL on the deployment's own external origin is rewritten to `api_internal_url` on a node that serves the route: MCP traffic on `all`, `api` and `worker`, the connector token accessor on `all` and `api` only.
- `McpSessionRepository::update_activity` touches an active session at most once every 30 seconds, and `accepts_external` extends an external session's expiry only when less than 59 of its 60 minutes remain.

## [0.89.1] - 2026-12-17

### Breaking

- `McpEventRepository::oldest` is removed; `purged_after(server, name, after)` replaces it. Migrate a caller by passing the event type and cursor.

### Fixed

- An `events/stream` subscriber is truncated only when retention deleted an event of its own type, on its own server, after its cursor; retention records its marks in `mcp_event_retention` (migration `023_mcp_event_retention`).
- Recording a tool execution under an id another writer has just recorded is a no-op instead of a duplicate-key error.

## [0.89.0] - 2026-12-16

### Changed

- MCP token validation takes the algorithm bound to the token's `kid` from the verification keyring.

## [0.88.0] - 2026-11-30

### Breaking

- `McpAccessOutcome` gains `Subscribed`, `ToolsetHostError` gains `DuplicateEvent` and `HeaderAnnotatedEvent`, and `McpDomainError` gains `EventTooLarge`. Migrate an exhaustive `match` by adding the arms.
- `ToolsetAuthz` gains `liveness`. Migrate a struct literal by adding the field (`AccountLiveness` in `systemprompt-runtime` is the implementation).

### Added

- MCP Events (SEP-3415) on the toolset host: `McpToolset::event_types`, `validate_subscription` and `accepts`; `events/list` and push delivery over `events/stream` with cursors, replay and `truncated`; `McpEventPublisher` with a keyed, at most 64 KiB event; `McpEventRepository`; `McpEventHub` and `McpEventsConfig`.
- An event stream closes at the expiry of the credential that opened it and at its maximum lifetime. The caller is attested when the stream opens and on every heartbeat; an inactive account or a revoked session is refused at open and terminated on the heartbeat.
- A service account's streams are counted against `max_streams_per_service_account`, judged from the account's kind.
- `mcp_session_cleanup` prunes published events after `event_retention_hours` (24).

## [0.87.0] - 2026-11-24

### Breaking

- `McpDomainError` gains `ExternalReauthRequired { server, message }`. Migrate an exhaustive `match` by adding the arm.

### Fixed

- `fetch_external_bearer`: a `401` from the token accessor is `ExternalReauthRequired` instead of `ExternalAuthUnavailable`.

## [0.82.0] - 2026-11-16

### Breaking

- `read_artifact_resource` takes the caller's `UserId`, and `McpArtifactRepository::find_by_id` is replaced by `find_owned(artifact_id, owner)`. Migrate by passing the authenticated caller.

### Fixed

- An artifact resource is read only by the user it was stored for; an artifact stored without an owner is read by no one.

## [0.81.0] - 2026-11-12

### Breaking

- A managed MCP server accepts identity only from a proxy-signed hop token: `create_router` takes a `HopVerifier`, `ContextPropagation` no longer reads `x-user-*` headers, and `JwtVerifier`, `services::auth`, `middleware::rbac::jwt`, `rbac::build_mcp_authz_request`, `McpHttpConfig.server_id` and `McpSessionRepository::find_initialize_params` are removed. Migrate by building every server through `create_router`.
- `HttpClientWithContext::{new, external, forwarding}` and `McpClient::new` take `McpClientLimits`, `McpClient::new` and `McpToolProvider::new` take a `SecretLookup`, and `McpTransportError` gains variants. Migrate by passing `McpClientLimits::from(&resilience)`.
- A spawned server receives only the database URLs, `VERIFICATION_KEYS` and the secrets granted under `secrets:`, and listens on loopback. Migrate by declaring `secrets:` on servers that need them.

## [0.77.0] - 2026-11-01

### Added

- Declarative toolsets: `McpToolset`, `ToolsetCall`, `submit_toolset!`, the generic `ToolsetServer` and `host::serve`, with per-tool and per-toolset access, `tools/list` filtered per caller and denials reported to recorders registered with `register_mcp_access_recorder!`. An unknown toolset id fails the host at start.

### Fixed

- The main server does not warn about toolsets only an MCP binary links.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `ReconcileParams` gains `owned: Option<&BTreeSet<ServiceName>>`; `McpOrchestrator::reconcile_owned` reconciles an owned set. Migrate struct literals by adding `owned: None`.
- **Breaking:** an output whose `terse_wire` is true carries only `artifact_id` and `mcp_execution_id` under `io.systemprompt/execution` in `_meta`.

### Added

- `terse_execution_meta`.
- A call whose token carries `interaction: non_interactive` is marked `UserInteractionMode::NonInteractive`.

## [0.74.0] - 2026-10-27

### Added

- `McpOutputSchema::terse_wire` sends an output once, as summary text and untagged structured content.

### Changed

- A tool result for a client that negotiates structured content but not the MCP Apps UI extension carries the output as JSON in its text block, after the summary, as the MCP specification asks.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `services::network::proxy::create_proxy_router` and `NetworkService::create_proxy` take the `reqwest::Client` they forward through; the process-wide proxy client is removed. Migrate by passing the caller's client.
- **Breaking:** `McpClient` is constructed with `McpClient::new(Arc<TokenCache>)` and its operations are methods; `McpToolProvider::new` takes the shared cache. Migrate by passing `AppContext::connector_tokens()`.
- **Breaking:** the `TaskContext`, `TaskManager` and `TaskOptions` re-exports are removed and `services::registry::trait_impl` is folded into `services::registry`. Migrate by importing from `rmcp::task_manager`.
- **Breaking:** `models::ExecutionStatus` is removed; `systemprompt_models::mcp::McpToolExecutionStatus` (adds `Timeout`) is the `mcp_tool_executions.status` vocabulary.
- **Breaking:** `services::database::sync::{cleanup_stale_services, delete_crashed_services}` are removed. Migrate by `ServiceRepository::reap_stale(&SubprocessLiveness)`.
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.
- readers of the config take it as an argument: `DefaultRssFeedProvider::new(content_repo, &Config, paths)`, `generate_feed_with_providers(&Config, providers)`, `client::external_auth::accessor_url(api_external_url, token_endpoint, &Config)` and `client::rewrite_url_for_internal_use(url, &Config)`. Migrate by passing the `Config` the `AppContext` holds.

### Changed

- The startup sync judges a recorded service by process identity only; the port probe is gone.
- The mcp owner reassignment is declared through `systemprompt_database::owner_reassignment!` and runs in one transaction.

## [0.71.0] - 2026-10-21

### Changed

- Governance types are imported from `systemprompt-governance`.

## [0.68.0] - 2026-10-14

### Changed

- The RBAC middleware takes the JWT `purpose` claim as the authenticated request context's caller purpose, so a service account's credential broker sees the run that issued the token.

## [0.66.0] - 2026-10-13

### Changed

- `rmcp` 3.3.0 → 3.5.1; the served revision stays `2026-07-28`. Public signatures use `ServerConfig`/`ClientConfig` in place of the deprecated `ServerInfo`/`ClientInfo` aliases.

### Added

- **Trace facts feed.** `trace_facts_mcp(keys)` and statement triggers on `mcp_tool_executions` (insert, update, delete) queue traces for the `trace_facts` projection. Migration 020 queues the traces of existing executions.
- `tool_result_ingest_marks` (schema + migration `018`): per replayed conversation `(user_id, scope_id, gateway_conversation_id)`, the last message index whose `tool_result` blocks the gateway ingested and the `tool_use_id` that pins it. `ToolResultIngestMarkRepository` (`find_mark`, `set_mark`, `list_settled_gateway_call_ids`), reached through `ArtifactIngest::ingest_marks()`; `ArtifactIngestRepositories` gains `ingest_marks`.
- Tool row facts: `mcp_tool_executions` gains `input_summary`, `is_builtin` and `artifact_kind`, and `mcp_artifacts` gains `artifact_kind`. They are stamped by `refresh_tool_row_facts(keys)` (schema `tool_row_facts.sql`), which statement triggers call for inserted rows and for rows whose payload hash or artifact shape changed. `is_builtin` is `server_name = source` unless the tool is an `mcp__` one; `artifact_kind` is `file`, `ui`, `card`, `body` or NULL. NULL `is_builtin` means not yet projected. Migration 019 adds the columns and queues existing executions on the `tool_row_facts` projection.

## [0.63.0] - 2026-10-07

### Breaking

- `McpToolExecutor::new(tool_usage_repo, intents, ingest, server_name)` takes a `DynToolCallIntentClaims` second; the crate no longer reads `ai_requests` or writes `ai_request_tool_calls`. An MCP server builds it with `Arc::new(AiRequestRepository::new(&db)?)`; in the runtime, `AppContext::tool_call_intents()`.
- `UiMetadata::to_json` is replaced by `UiMetadata::tool_ui_meta`, returning the typed `ToolUiMeta`; `json_to_js_literal` takes any `Serialize` value.
- `McpDomainError::Internal` is removed (match e.g. `ProcessDiedDuringStartup`, `HealthValidationFailed`, `ServiceRowMissing`, `BuildFailed`, `UnsafeMediaUrl`, `PortNotReleased`, `PortStillOccupied`); `McpDomainError::Config` wraps `GlobalConfigError` and `ConfigValidation` wraps `ServicesValidationError`.
- `services::LifecycleOrchestrator` is renamed `LifecycleService`; `services::orchestrator::handlers` is `subscribers`, with `EventSubscriber`, `DatabaseSyncSubscriber`, `LifecycleSubscriber`, `MonitoringSubscriber` and `EventBus::register_subscriber`; `middleware::session_handler::DatabaseSessionManagerError` is `DatabaseSessionHandlerError`.
- `RoleProvider`, `ContextProvider`, `AgentRegistryProvider`, `McpRegistry` and `McpDeploymentProvider` are native async traits; the `DynMcpDeploymentProvider`, `DynMcpRegistry` and `DynMcpToolProvider` re-exports are removed. Migrate by removing `#[async_trait]` from implementations.
- Artifact execution ids are `McpExecutionId` and `ExecutionMetadata::to_object` returns `Result<Map, serde_json::Error>`.
- `services::process::cleanup::cleanup_port_processes` is removed; call `services::network::port::cleanup_port_processes(port, &service)`, which stops only marker-verified children. A server declaring `port: 0` is not spawnable.
- `McpOrchestrator::restart_services` runs the stop/start pipeline and returns a typed `McpRestartOutcome` per server; `restart_services_sync` is removed.
- Server, service and tool identities are typed; wire codecs come from `systemprompt-wire` and manifest types (including `McpDeploymentProvider`) from `systemprompt-manifest`. Providers read host handles through the typed `Dependencies` map.

### Changed

- Children are supervised through `systemprompt_loader::subprocess`; errors propagate with their sources rather than being logged on the way up.

### Fixed

- Port 0 is never resolved to a process, and an unverified port holder is never signalled.
- The image renderer reads `url` (the wire field) instead of `uri`, so remote file-part images render; image artifact parts decode through typed structs.
- A tool-execution completion whose output cannot be serialised fails instead of being logged and dropped.
- `build_and_restart_services` reports how many servers it restarted, so a `--build` restart naming no server errors.
- MCP requests carry exactly one `Authorization` header; empty required-scope lists are denied explicitly.

### Removed

- The continuous health monitor, the `HealthCheckFailed`/`ServiceRestartRequested` pipeline, dead sync-repair functions, `orchestration/` (`McpToolLoader`) and `RegistryService`'s `McpToolProvider` impl.

## [0.60.0] - 2026-09-23

### Removed

- Migration `017_retire_reporting_capture` drops the reporting capture triggers and `reporting_source_*` views on `mcp_tool_executions` (with `lock_mcp_reporting_sources`); `reporting_capture.sql` and `reporting_privacy.sql` leave the declarative schema.

## [0.59.1] - 2026-09-23

### Fixed

- `terminate_gracefully_verified` waited on `live_pid_is_subprocess`, which
  returns `false` for any `/proc/<pid>/environ` read error, so a still-live
  child read as terminated and the function reported a death it had not
  observed. The wait is now `!process_exists(pid) || is_zombie(pid)`; identity
  is established before the signal is sent and does not need re-checking.

## [0.59.0] - 2026-09-22

### Breaking

- **Breaking:** `ToolExecutionResult.completed_at` is `Option`. A hook-only row — an in-process call no server observed — stores `execution_time_ms` NULL rather than the ~0 ms its own timestamps implied, so averages and percentiles ignore it by construction.

### Added

- `tool_call_ledger.is_builtin` (`server_name = source`): a host-native tool such as `Bash` or `AskUserQuestion` is recorded under the vantage point's own name and is not an MCP server, so consumers stop re-deriving that predicate.
- `INTENT_CLAIM_WINDOW_SECONDS` is exported, so the in-process and proxy correlators share one window instead of each duplicating 120.

### Changed

- The server stamps its own id on its transport sessions (`McpHttpConfig.server_id`) and the gateway proxy stamps the verified user and the routed service as it caches the session's identity. `mcp_sessions` rows were created with `mcp_server_id` and `user_id` both NULL, so nothing downstream could say which server a session belonged to or who was on it. Existing rows are left alone; `COALESCE` keeps whichever side wrote first.
- An in-process execution that finds no intent to claim records the session id, the tool and the window at `info`, and a successful claim logs at `debug`. The `Ok(None)` arm was silent, so a missed claim and a genuinely empty window were indistinguishable — 303 in-process executions on one instance carried no `ai_tool_call_id`, 138 of them with a claimable intent. No behaviour changes; this is instrumentation until a run says what is happening.

### Fixed

- A tool call is recorded once. The proxy recorded a call as it ran and the client's `PostToolUse` hook wrote a second row for the same call, and the fingerprint step meant to join them never matched — the hook's `session_id` is the Claude Code uuid while the proxy's is the JWT `sess_…`, and the payload digests differ — so 0 of 34 proxy rows carried an `ai_tool_call_id` and every consumer of `mcp_tool_executions`, `tool_call_ledger` and the reporting projection double-counted. A client-reported result now pairs with the newest unattested server-observed execution of the same tool by the same user inside 30 s (`PROXIMITY_WINDOW_SECONDS`) before the fingerprint step runs; on a hit the hook's artifact attaches to that execution, its `tool_use_id` is stamped `inferred`, and no second row is written. The fingerprint step stays for OpenCode and other hosts, and migration `014` folds the duplicated history, re-pointing gateway intents and any artifact the server row lacked.
- An external-server execution claims the tool-call intent that asked for it. `with_claimed_intent` was reachable only from `McpToolExecutor::execute`, so a proxied call wrote `ai_tool_call_id: None` — 247 proxy executions, none paired, on a dump where eight of nine configured servers are `type: external`. The claim runs at finalize, makes the pairing `inferred` and never `exact`, and a claim failure leaves the execution unpaired rather than failing a call that has already returned.
- `mcp_proxy_identities.auth_token` held the caller's bearer JWT in clear — 18 live tokens readable from a backup. It cannot be hashed, because the proxy replays it upstream, so it is sealed with the at-rest cipher and a row that will not open is dropped rather than trusted. Migration `016` deletes the existing rows: this migration has no key, they must not stay readable, and the table is a 24-hour cache the next authenticated `initialize` rebuilds.

### Removed

- The plane's prefix-duplicate indexes, each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.58.0] - 2026-09-21

### Fixed

- Migration `008_artifact_narrow_waist` declares both checksums it shipped under (`@supersedes-checksum`): a database fresh-installed on 0.55.0 was stamped with the edited text and refused every later boot on checksum drift; its row now moves to the current text without running anything.
- Migration `010_reporting_capture_contract` recreated the `mcp_tool_executions` capture trigger with `EXECUTE FUNCTION sp_capture_reporting_change()`, a function only the events extension's declarative schema defines, in the dependent phase after every migration. A database that had never booted on a reporting-era core (any self-host upgrade from before 0.55) failed to start on `function sp_capture_reporting_change() does not exist`. The slot is tombstoned — the view and trigger are declarative state and re-established on every boot — and the outbox fact repair moved to `013_reporting_fact_repair`, guarded on `event_outbox.fact` existing so it also runs ahead of the events migrations.

## [0.56.0] - 2026-09-18

### Fixed

- `services::client::validation` sends `tools/list` with `params: {}` (`Some(PaginatedRequestParams::default())`) instead of the `"params": null` rmcp emits for `None`, which a strict server (Google's Discovery Engine MCP) refuses with `-32602`.
- `fetch_external_bearer`: a non-2xx from the token accessor carries the body's `error` (first 240 characters, `ACCESSOR_ERROR_MAX_CHARS`) into `McpDomainError::ExternalAuthUnavailable.message` — "token accessor returned status 401 Unauthorized: Connector grant rejected (unauthorized_client); reconnect required" — and logs it at `warn` with `server`, `status` and `reason` fields.
- `services::network::proxy::forward_request` logs the upstream error (`target: "mcp::proxy"`) before answering 502 instead of discarding it.

## [0.55.1] - 2026-09-18

### Fixed

- Migration `008_artifact_narrow_waist` is restored to its applied text (0.55.0 edited it; databases that had run it refused to start on checksum drift). Migration `012_artifact_source_repair` returns executions whose artifact is stamped `in_process` to that source.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** every tool result is ingested through `ArtifactIngest` (`services::artifact_ingest`): `McpToolExecutor::new` and `McpResponseBuilder::build` take `Arc<ArtifactIngest>` / `&ArtifactIngest` instead of `McpArtifactRepository`; `ArtifactIngest::new(ArtifactIngestRepositories, Option<Arc<SecretScanner>>)` with `repository::ArtifactIngestRepositories::new(&DbPool)`.
- **Breaking:** `ToolExecutionRequest` gains `source: ExecutionSource`; `ToolExecution` gains `source` and `correlation: Correlation`. `ToolUsageRepository::find_by_fingerprint(&SessionId, tool_name, payload_sha256, window)` and `find_unclaimed_intent(&SessionId, ..)` take typed session ids; `log_execution_sync_with_id`, `mark_correlated` and `claim_intent` are new.
- **Breaking:** `McpArtifactRecord` / `CreateMcpArtifact` carry keyed columns (`session_id`, `trace_id`, `ai_tool_call_id`, `tool_name`, `source`, `payload_sha256`, `payload_bytes`, `ArtifactShape`) instead of the JSON envelope; `mcp_artifacts(mcp_execution_id)` is unique.
- **Breaking:** an `external` server declares no `binary` / `package` / `port` (`McpServerInfo.port`, `McpServerState.port`, `McpServiceStatus.port`, `McpServerSummary.port` are `Option<u16>`, `McpStatusEntry.binary` is `Option<String>`); spawn, port-probe and reconciliation resolve the pair through `services::SpawnTarget` (`spawn_port()` / `spawn_binary()`) and return `McpDomainError::Configuration` for a server with neither. `DeploymentService::get_server_{port,binary,package}` are removed.
- **Breaking:** `McpToolHandler` and `object_input_schema` live in `tool::handler`.

### Added

- `ArtifactIngest` resolves the execution by exact key (`_meta` execution id, `ai_tool_call_id`) or by fingerprint within `FINGERPRINT_WINDOW_SECONDS` (120 s, recorded as `inferred`), runs the secret scanner (redacting in place) and the caller's `ArtifactScanner` before any row is written, stores the body once by digest in `artifact_payloads`, records a caller-minted `mcp_execution_id` unknown to `mcp_tool_executions` before the artifact references it, and enriches rather than duplicates a call seen from another vantage point. The executor claims the gateway's unclaimed intent for the same session and tool suffix and writes `ai_request_tool_calls.mcp_execution_id`, so one MCP call from a Claude Code session is one artifact.
- The tool loader lists an `external` server's tools straight from its `endpoint` (registry metadata `status: external`) instead of looking for a service row it never has.
- Migrations `008_artifact_narrow_waist` (`artifact_payloads`, `mcp_artifact_findings`, the keyed `mcp_artifacts` / `mcp_tool_executions` columns and CHECKs), `009_mcp_sessions_cascade` (`mcp_sessions.user_id` `ON DELETE CASCADE`) and `010_reporting_capture_contract`.

### Fixed

- The wire `structuredContent` carries the typed tool output again (`response::wire`; the stored artifact envelope was sent, so every call failed the client's `outputSchema` validation); the stored copy is substituted only under redaction and unwrapped first. A declared known artifact type that does not deserialise as itself is stored as declared and logged instead of being demoted to `tool_result`.
- The `mcp_tool_executions` reporting capture emitted `source` / `correlation` / `payload_sha256`, which the reporting contract does not list, so `begin_user_privacy()` raised on any instance that had run an MCP tool; migration `010_reporting_capture_contract` restores the column list and repairs queued `event_outbox` facts in place.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `McpOrchestrator::new(service_repo, app_paths, registry)` no longer takes a `DbPool`; the SQLite-flavoured `services::schema::SchemaValidator` / `SchemaValidationMode` / `SchemaValidationReport` and the orchestrator's `validate_schemas` step are removed (they could never succeed on Postgres and downgraded to warnings). Managed-service schemas are applied by the database migrations.
- **Breaking:** `DatabaseService::update_service_status(name, ServiceLifecycleStatus)` takes the typed lifecycle status; `McpEvent::ServiceStarted.process_id` is `Option<u32>`.
- **Breaking:** `services::network::port::{is_port_in_use, is_port_responsive}` and `NetworkService::is_port_responsive` are `async` (tokio probes with a timeout, no blocking connect on the runtime); `find_available_port` and `cleanup_port_resources` are removed.
- **Breaking:** `fetch_external_bearer(.., broker_secret: &str, ..)` — the credential-broker secret is required; a missing `mcp_credential_broker_secret` is `McpDomainError::Configuration` before any accessor call.
- **Breaking:** `UiRenderer::render` is synchronous (no `#[async_trait]`); `UiRendererRegistry::render` and `artifact_ui_resource` are plain functions.
- **Breaking:** `middleware::rbac::try_proxy_verified_auth` returns `Option<AuthenticatedRequestContext>`; the proxy-verified path now runs the per-server authz hook like the JWT path.
- **Breaking:** `HttpClientWithContext::{new, forwarding, external}` return `Result<Self, McpTransportError>`; the guarded client is built once and a failure is reported at construction. `McpTransportError::ClientUnavailable` is removed. Migrate by propagating the constructor error.

### Added

- `ToolUsageRepository` implements `systemprompt_traits::ToolExecutionLookup`.
- `repository::McpOwnerReassignment` implements `systemprompt_traits::OwnerReassignment` over tool executions, artifacts and MCP sessions in one transaction; session-scoped identity caches minted for the old user are deleted rather than rebound.
- The extension installs `reporting_capture.sql` / `reporting_privacy.sql` (migration 006): the `reporting_source_mcp_tool_executions` view and transactional capture trigger feeding the analytics projections.
- `ProxyIdentityRow::roles` persists the caller's roles with the session identity (`mcp_proxy_identities.roles`, migration 007).

### Changed

- Failed-auth diagnostics no longer log the `authorization` header value.
- `McpToolProvider::list_tools` reports servers that could not be listed in `ToolInventory::failed_servers` instead of returning fewer tools; `health_check` propagates a registry error instead of reporting an empty fleet; a tool call without `x-user-id` is `ToolProviderError::AuthorizationFailed` rather than running as the server owner.
- `has_server_permission` withholds a server the registry does not know.
- Reconciliation and start-up propagate registry-row read errors instead of treating them as "not found"; `ServiceFailed` writes the shared `error` status so crashed services are reaped.
- Form renderers JSON-encode `submit_tool` into the page script; media, image and list renderers only render `http(s)` and `data:` media URLs (a `javascript:` source is a render error, a `javascript:` list link is dropped).
- The registry and tool-provider seams return `McpRegistryError`; `McpServerState` carries a `McpServerId` and a `McpServerStatus`.

### Fixed

- Proxy-verified requests read `x-user-roles` and evaluate the authz hook with the caller's roles, client id and act chain instead of an empty subject.

### Removed

- `ToolUsageRepository::{update_context_timestamp, find_context_id, list_tool_stats}` and `models::ToolStats`; the repository no longer writes the agent-owned `user_contexts` table.

## [0.52.0] - 2026-09-14

### Breaking

- **Breaking:** `fetch_external_bearer` takes the credential-broker secret as `Option<&str>`; `resolve_external_bearer` reads it from the secrets document under `client::external_auth::BROKER_SECRET_KEY` (`mcp_credential_broker_secret`). The `MCP_CREDENTIAL_BROKER_SECRET` environment fallback is removed; on an environment-sourced deployment list the variable in `SYSTEMPROMPT_CUSTOM_SECRETS`.

## [0.50.0] - 2026-09-10

### Fixed

- The MCP HTTP transport and the external bearer-accessor call run on guarded outbound clients, so an external server address that resolves into a blocked range is refused when the socket is opened. `McpTransportError::ClientUnavailable` reports a client that could not be built; the transport previously fell back to `reqwest::Client::default()`, which carried no guard and no configured timeouts.

## [0.49.0] - 2026-09-09

### Added

- An external server declaring a `connector` resolves to the gateway-owned connector token endpoint when it declares no explicit `external_auth`, so a personal-account OAuth connector needs no hand-written token route.

## [0.48.0] - 2026-09-08

### Fixed

- Persist external MCP session bindings in PostgreSQL with caller and credential checks, expiry, and primary-only reads.
- Authenticate bearer-accessor requests with the optional credential broker secret.

### Removed

- The hidden `test_api` module; the RBAC JWT helpers, orchestrator cleanup and schema-sync passes, and chart scale helpers are public in their own modules.

## [0.47.0] - 2026-09-06

### Changed

- `stamp_request_metadata` is generic over the header map's hasher, so a caller holding a `HashMap` with a non-default `BuildHasher` no longer has to rebuild it.
- The RBAC middleware passes the merged marketplace attribute floor by reference, following `member_attribute_floor`'s move to an owned map that merges every enabled marketplace's `access.attributes` bag.
- The client, orchestrator and RBAC modules expose `#[doc(hidden)] pub` test seams so the separate test workspace can drive them in-process. Modules widen only to `pub(crate)`; no logic, signature or behaviour changes.

## [0.46.0] - 2026-09-04

### Fixed

- Artifact prose rendering supports bold, inline code and bullet lists with paragraph-based spacing. Result-table cells wrap without forcing all columns to the width of the longest value.

## [0.44.0] - 2026-09-02

### Added

- MCP proxy identities live in Postgres, so a session established against one replica is recognised by every other.

### Fixed

- Session recovery and registry lookups read the primary, which a read replica was answering staler than the session lifetime allowed.

## [0.43.0] - 2026-09-01

### Fixed

- The MCP spawner passes the deployment-host marker through to child processes. `build_environment` clears the child environment and rebuilds it from an allowlist, so every MCP subprocess on a deployed host believed it was off-host and died resolving a tenant store no deployed container has.

## [0.42.0] - 2026-08-31

### Fixed

- Chart SVG scales no longer mis-place ticks on a degenerate domain.

### Changed

- Client elicitation and the chart-SVG templates follow the rustdoc placement rule.

## [0.41.0] - 2026-08-28

### Added

- `mcp_tool_executions.actor_kind` and `actor_id` (nullable, indexed; migration `003`) record which surface invoked the tool. `request_method` and `request_source`, which the table already had, are now written by both insert paths.

### Changed

- The authz request built for an MCP server carries the server as the actor (`Actor::mcp`), the token's `client_id` and `session_id`, and the request's own `trace_id` rather than a freshly generated one, so the audit row joins to the request that caused it.

### Fixed

- A propagated `x-agent-name` that fails validation is a `ConfigurationError` on the tool-provider path and an `InvalidHeader` in `RequestContext::from_headers`, instead of a panic.

## [0.40.0] - 2026-08-26

### Fixed

- The streamable-http transport's `auth_header` receives the bare token; pre-formatted `Bearer <jwt>` values were sent as `Bearer Bearer <jwt>` and rejected by strict validators.

## [0.38.0] - 2026-08-25

### Changed

- The BSD/GNU `ps` divergence lives in `services/process/ps.rs`; `monitor` and `pid` delegate to it rather than each shelling out with their own flags.

## [0.36.0] - 2026-08-23

### Breaking

- **Breaking:** `McpDomainError` gains a `PortHolderUnverifiable { port, pid, service }` variant. Migrate by adding an arm to any exhaustive `match` over the enum.

### Added

- `classify_port_holder` distinguishes a port holder whose identity cannot be established from one established as foreign, and `cleanup_port_processes` reports the two separately. The old message blamed "another systemprompt installation or an unrelated service" for what was, on a platform without an identity check, simply unknown.

### Fixed

- Port reclamation works on macOS. Every holder used to classify as foreign there, so a `SIGKILL`ed server's own orphaned MCP child kept its port and the next start failed with `PortOwnedByForeignProcess` instead of reclaiming it.
- `get_process_info` returned `None` for every pid on macOS: it asked `ps` for the GNU-only `cmd` output keyword, which BSD `ps` rejects outright, so the command failed and the result was read as "no such process". It now asks for `command`, accepted by both.
- `find_process_on_port_with_name` never matched on macOS, silently skipping the by-name port cleanup the orchestrator's rebuild path depends on. `ps -o comm=` yields a bare command name under GNU `ps` but a full executable path under BSD `ps`; the value is now normalised to the file name before it is compared with the configured server name.

## [0.33.0] - 2026-08-20

### Added

- `build_tool_list_result` and `build_resource_template_list_result` helpers construct list results with the protocol-appropriate SEP-2549 cache metadata applied.

### Fixed

- `tools/list` results were missing the SEP-2549 `ttlMs`/`cacheScope` cache metadata required by protocol `2026-07-28`; tool and resource-template list results are now stamped like the resource list/read results.

## [0.32.0] - 2026-08-18

### Breaking

- **Breaking:** built against `rmcp` 3.1.3; re-exported `rmcp` types follow. Migrate by building against the same `rmcp` minor.
- **Breaking:** `execute_tool_call` takes an optional `SharedElicitationDelegate` as its final argument. Migrate by passing `None`, or use `McpClient::call_tool`, which is unchanged.

### Added

- Protocol `2026-07-28` support with backward compatibility: `mcp_protocol_version` is pinned to `2026-07-28`, `mcp_supported_protocol_versions` exposes the full negotiable set, and `create_router` serves legacy sessions and stateless `2026-07-28` requests from the same service.
- `ElicitationDelegate` / `SharedElicitationDelegate` route server elicitation requests (form and URL modes) to a human; the elicitation capability is only advertised when a delegate is installed, and requests received without one are declined.
- The `io.modelcontextprotocol/tasks` extension is declared in `build_extension_capabilities` and the outbound client capabilities; task handles from `tools/call` are polled to completion, and `TaskManager`, `TaskContext`, and `TaskOptions` are re-exported for server binaries.
- `Mcp-Method`/`Mcp-Name` operation headers are logged on inbound requests and forwarded across `create_proxy_router`.
- `tools/list` pagination cursors are followed to exhaustion.
- Resource list/read results carry SEP-2549 `ttlMs` and `cacheScope`.

### Fixed

- `create_proxy_router` streams response bodies and preserves upstream response headers instead of buffering the body and dropping every header; hop-by-hop headers are stripped and oversized request bodies are rejected with `413`.

## [0.30.1] - 2026-08-07

### Fixed

- `resolve_artifact_type` reads the canonical `x-artifact-type` tag before the `artifact_type` serde envelope tag when falling through a `cli` envelope, matching the agent-side type inference.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `McpToolExecutor::execute` and `McpResponseBuilder::new` take a `&ClientProfile` describing the negotiated client. Migrate by building one inside `call_tool` with `client_profile_from_peer(&context)`, or from persisted `initialize` params with `client_profile_from_stored`.
- **Breaking:** tool results are shaped per client. The embedded `ui://` resource and `io.systemprompt/ui-resource-uri` are sent only to hosts that negotiated the `io.modelcontextprotocol/ui` extension; `structuredContent` only to clients on protocol `2025-06-18` or later; any other client — including one whose `initialize` declaration is unknown — receives text content only, with the artifact body folded into the text block.
- **Breaking:** `McpResponseBuilder::new` accepts `ToolIdentity::new(server_name, tool_name)`. Migration `002_artifact_server_name_repair` updates stored artifact server names from execution records.
- **Breaking:** `structuredContent` and the advertised `outputSchema` carry the tool's typed output directly instead of the `ToolResponse` envelope, and execution provenance (including `artifact_id` and `mcp_execution_id`) moves to `_meta["io.systemprompt/execution"]`. Bare snake_case `_meta` keys are gone — MCP reserves unprefixed `_meta` keys. Migrate consumers by reading the payload from `structuredContent` and identifiers from the meta key.

### Added

- `McpOutputSchema::text_body` names the plain-text body of an output; text-bearing artifacts provide it so text-only clients receive the data, and other outputs fall back to pretty-printed JSON under the summary.
- `McpToolHandler::read_only` (default `false`) advertises the MCP `readOnlyHint` annotation, and `McpToolHandler::tool_definition` builds the canonical `tools/list` entry — name, description, both schemas, the annotation, and the UI meta — so servers stop hand-rolling `Tool` values that drift from the wire contract.

### Fixed

- Artifact `ui://` resource URIs name the MCP server that minted them instead of the tool, so hosts that validate the URI authority against the connector name can resolve the resource. A migration repairs previously persisted `mcp_artifacts` rows from the execution record.
- `McpOutputSchema::validated_schema` guarantees an **object schema**: `"type": "object"` is inserted at the root when schemars omits it. The MCP spec requires a tool's `outputSchema` to be an object schema, and Claude Desktop enforces it strictly — a tagged-enum output (`CliArtifact`) previously advertised a bare `oneOf` with no `type`, and the client parked the entire server at connect time on the first such tool. Sound for every implementor: tagged-enum variants all serialize as objects.

## [0.29.0] - 2026-08-05

### Changed

- The RBAC middleware sources the marketplace attribute floor from `systemprompt_security::authz::member_attribute_floor`; the dependency on `systemprompt-marketplace` is removed.

## [0.28.0] - 2026-07-31

### Added

- The outbound MCP client declares the Enterprise-Managed Authorization extension in its `ClientCapabilities`, which tells a server it may answer an unauthenticated call with an EMA challenge instead of driving us into an interactive authorization redirect no user is present to complete.
- `AuthChallenge` parses a `WWW-Authenticate` challenge and `ProtectedResourceMetadata` describes what the resource behind it expects, so a 401 from an MCP server now says whether an ID-JAG is wanted and which authorization servers issue it, rather than echoing the raw header. The metadata URL comes from the peer, so it is dialled only through the shared outbound guard.

## [0.27.0] - 2026-07-29

### Breaking

- **Breaking:** `McpConnectionResult.tools_count`, `HealthCheckDetails.tools_available`, `ServiceStatus.tools_count`, and `McpServiceStatus.tools_count` are `Option<usize>`. `None` means the tool list was never enumerated — an OAuth-gated server is probed for reachability only — and `Some(0)` means a server was asked and answered with none. Migrate by matching on the option at each render site.

### Added

- `mcp_session_cleanup` reads its retention window from the `retention_days` job parameter (default 7, the previous constant).

### Fixed

- Startup no longer reports `tools=0` for an OAuth-gated MCP server. The fabricated zero read as "this server exposes no tools" on the startup log, `ServiceStatus`, and the `McpServerReady` event alike. The startup line now omits the `tools` field when the count is unmeasured, carries `validation_type`, and reads "MCP service validated; tool list not enumerated".

- `validate_connection` reports a name and version for a peer that sends no `Implementation`, which a server answering `server/discover` (SEP-2575) is permitted to do. Both fall back to the configured service name and `1.0.0`.

### Changed

- The MCP SDK moves from `rmcp` `3.0.0-beta.1` to the released `3.0.0`. The enabled feature set is unchanged.

## [0.26.0] - 2026-07-28

### Breaking

- **Breaking:** dashboard and chart renderers consume typed artifact models with `section_type`, `section_id`, `layout` and nested `data`. Mismatched section data is a render error. The transformer does not emit chart/dashboard `rendering_hints`.
- **Breaking:** charts are inline SVG rendered by the new `chart_svg` module rather than Chart.js. Neither renderer loads a script from `cdn.jsdelivr.net` any more, so both emit a plain strict CSP in place of one exempting that host, and `assets/js/chart.js` is deleted. A rendered artifact now draws identically with no network. Anything asserting on the old `<canvas>`, on `window.CHART_CONFIG`, or on the CDN in a CSP header needs updating.

### Added

- `ArtifactTheme` and `register_artifact_theme!` let a deployment restyle rendered artifact UI without forking a renderer. Every stylesheet addresses colour, radius, shadow, and type through the `--mcpui-*` custom properties in `tokens.css`; a registered theme re-declares some or all of them and inherits the rest, with `extra_css` for what a custom property cannot express. Registration is compile-time, matching the existing scanner and route-selector registries.

### Fixed

- Typed `DashboardSection` payloads render their bodies, ids, layout widths, and ordering; `Timeline` and `Text` sections render (a timeline section previously fell through to empty text).
- Chart titles, chart types, and axis labels survive storage. The chart renderer read them exclusively from `metadata.rendering_hints`, which the stored-artifact path never populated — every stored chart rendered as an untitled bar chart.

## [0.25.0] - 2026-07-27

### Fixed

- MCP server subprocesses are spawned through `subprocess::spawn_supervised`, so the kernel `SIGTERM`s them if the supervisor dies rather than leaving them holding their ports.
- The event bus no longer logs `error=channel closed` when publishing an event with no broadcast subscribers. `broadcast::Sender::send` returns that error precisely when the receiver count is zero; nothing was closed and nothing was lost, since the handler fan-out is a separate list that still runs.
- `DeploymentService::validate_config` no longer validates the merged configuration a second time; `ConfigLoader::load` has already validated what it returns.

## [0.24.0] - 2026-07-26

### Breaking

- **Breaking:** the MCP SDK moves to rmcp `3.0.0-beta.1`, which changes two `ServerHandler` return types every downstream server implementation overrides. Migrate by returning the response enum: `call_tool` yields `CallToolResponse` and `read_resource` yields `ReadResourceResponse`, both reachable from the old result type with `.into()`.
- **Breaking:** rmcp's paginated result types (`ListToolsResult`, `ListResourcesResult`, ...) gained `result_type`, `ttl_ms`, and `cache_scope` fields, so struct literals no longer compile. Migrate by constructing them with `T::with_all_items(items)`.
- **Breaking:** `tools/call` responses now carry a `"resultType": "complete"` discriminator on the wire (SEP-2663). Results serialized before this release still deserialize, defaulting to `complete`, but strict JSON consumers must tolerate the new field.

### Added

- `MAX_REQUEST_BODY_BYTES` (4 MiB) is applied to the MCP router explicitly, so oversized POST bodies get a `413` at a limit this crate owns rather than one inherited from the SDK.
- The streamable-HTTP client enforces rmcp's `max_sse_event_size` budget. Previously the setting was accepted and silently ignored, because the SDK can only apply it inside a client implementation and ours parses SSE itself.

### Changed

- `HttpClientWithContext::get_stream` takes `session_id: Option<Arc<str>>`, matching rmcp 3.0's stateless-resume path; `None` omits the session header and resumes from `last_event_id` alone.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** the `cli` module and its `start_services`, `stop_services`, `show_status`, and `list_services` display helpers are removed; the CLI drives `McpOrchestrator` directly. Migrate by calling the orchestrator methods and rendering the result with your own output sink.

### Changed

- The UI renderer emits card, list, and table content as structured JSON values rather than pre-formatted strings, so `--json` output carries real nested JSON.

## [0.22.0] - 2026-07-21

### Breaking

- **Breaking:** `CspPolicy` gains a `media_src` field, emitted as the `media-src` directive. Migrate by constructing policies through `CspBuilder` rather than a struct literal.

### Added

- Tool results always carry the `io.systemprompt/ui-resource-uri` `_meta` key (`UI_RESOURCE_URI_META_KEY`) naming the artifact's `ui://` resource, so a host that does not forward embedded resource content blocks can reach the rendered artifact through `resources/read`.
- `artifact_resource_uri` and `parse_artifact_resource_uri` build and parse `ui://` artifact resource URIs; `artifact_shell_template` exposes the artifact shell markup.
- Tool results embed the server-rendered artifact as a `text/html;profile=mcp-app` resource block, and `read_artifact_resource` serves the same markup from `resources/read`.
- `PresentationCardRenderer`, `MessageRenderer`, `AudioRenderer`, `VideoRenderer`, and `CopyPasteTextRenderer` complete `create_default_registry` coverage of every `CliArtifact` variant.

### Changed

- `tool_ui_meta` builds `_meta.ui` from the typed `McpUiToolMeta` and also writes the legacy `ui/resourceUri` key for hosts that predate it.
- Rendered artifact documents carry the generated `MCP_UI` method constants and report their `{width, height}` to the host through `ui/notifications/size-changed`.
- `TableRenderer` reads rows from `items`, the field `TableArtifact` serializes, alongside `data` and `rows`.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- rmcp is upgraded to 2.x (MCP 2025-11-25 specification alignment). Public surfaces that carried `Content`/`RawContent` now use `rmcp::model::ContentBlock`; resource metadata is built through the `Resource` builder and resource sizes are `u64`. The JSON wire format is unchanged.
- The minimum supported Rust version is 1.94.

## [0.18.0] - 2026-07-01

### Added

- `McpClient::resolve_external_proxy_target` returns the provider URL and per-user outbound headers for an external MCP server, letting an HTTP gateway forward to the provider with a server-side-minted bearer while withholding the systemprompt credential.

### Changed

- Accessor-backed external MCP servers (those declaring `external_auth`) are reported healthy without an unauthenticated provider probe. The monitor holds no per-user token to authenticate with, so the previous probe reported such servers as spuriously unhealthy.

## [0.17.0] - 2026-06-24

### Changed

- The streamable-HTTP MCP client runs on the workspace `reqwest` (0.12) through rmcp 1.8's transport trait, supplying its own context-propagating HTTP client instead of rmcp's bundled reqwest-backed transport. This removes a duplicate `reqwest` 0.13 from the dependency tree.

## [0.16.1] - 2026-06-22

### Fixed

- External MCP servers are no longer started as local subprocesses. Enabling an external server alongside internal ones previously aborted startup when the orchestrator tried to spawn the external server as a process (resolving an empty binary path); external servers now have no lifecycle footprint and are reached only at their configured remote endpoint.

## [0.16.0] - 2026-06-22

### Breaking

- **Breaking:** The `McpServerRegistry` type alias is removed. Migrate by using `RegistryService`.
- Error enum tuple variants that wrapped a bare message string are now struct variants with a named `message` field; match arms and constructors change from `Error::Foo(msg)` to `Error::Foo { message: msg }`.
- The minimum supported Rust version is 1.88.

### Added

- External MCP servers resolve a per-user third-party bearer from an extension-served accessor (`external_auth.token_endpoint`) and inject it on the configured header, replacing the systemprompt credential so nothing internal reaches the third party. Static `headers` configured on the server are also forwarded.

### Changed

- Over-long functions were split into focused helpers to satisfy the workspace's 75-line function ceiling. No behavioural or API change.

### Fixed

- External MCP servers are now reached at their configured remote endpoint for tool calls instead of the internally-derived gateway URL.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.1] - 2026-06-01

### Fixed

- MCP server cleanup never signals the calling process when tearing down a managed child server.

## [0.13.0] - 2026-05-28

### Changed

- `mcp::Deployment.endpoint` is now `Option<String>`. For `internal` servers it must be a relative path (e.g. `/api/v1/mcp/<name>/mcp`) or omitted; absolute URLs are rejected at config-load time. The gateway derives the public URL from `server.api_external_url + endpoint`. `external` MCP servers continue to accept absolute upstream URLs.
- `Deployment.mcp_servers` and related catalog lists adopt `PluginComponentRef { source, include, exclude }` for uniformity with the rest of the services config; flat-list YAML is rejected.
- `port_probe::is_port_in_use` is now bound by a 1 s connect timeout.
- `BridgeHookError::HookTokenRejected { status, body }` is now a typed variant on the bridge hook path, replacing the prior stringly-typed wrapping; lets the API gateway surface the upstream rejection body to clients.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Changed
- Workspace-aligned release. MCP server lifecycle and transport surfaces unchanged.

## [0.10.2] - 2026-05-15

### Added
- Resilience layer around MCP tool calls: a per-attempt timeout, retry with
  exponential backoff, a per-server circuit breaker, and a concurrency limit,
  configured via the `mcp.resilience` block. Health-check failures feed the same breaker.
- `McpDomainError::Timeout`, `CircuitOpen`, and `DependencyUnavailable` variants,
  plus `McpDomainError::classify`.

### Changed
- **Breaking:** `McpToolProvider::new` now takes a `&ResilienceSettings` argument.
- **Breaking:** the `mcp` config block replaces the flat `connect_timeout_ms`,
  `execution_timeout_ms`, and `retry_attempts` keys with a nested `resilience` block.
- MCP tool-call RPCs are now bounded by an execution timeout; previously only
  connection setup was bounded.

## [0.9.2] - 2026-05-14

### Changed

- Normalised changelog format to match workspace standard.

## [0.4.3] - 2026-04-29

### Fixed

- Propagate `MANIFEST_SIGNING_SECRET_SEED` into spawned subprocess environments so manifest signing seeds remain stable across launches.

## [0.1.18] - 2026-03-27

### Added

- MCP request logging middleware capturing method, URI, session ID, and auth status.
- Proxy-verified identity auth flow in RBAC middleware.
- Stale session cleanup in `DatabaseSessionManager`.

### Changed

- Upgraded to Rust 2024 edition.
- Split the dashboard UI renderer into focused modules.

### Fixed

- MCP session loss no longer produces 404 on SSE reconnect; sessions persist to the database.
- Moved MCP session auth to the proxy layer with trusted identity headers.

## [0.1.6] - 2026-03-05

### Added

- `artifact_type()` and `artifact_type_name()` methods on the `McpOutputSchema` trait.
- `McpOutputSchema` implementations for Audio, Chart, Cli, CopyPasteText, Dashboard, Image, List, PresentationCard, Table, Text, and Video artifacts.

### Changed

- **Breaking:** Renamed `call_tool` to `McpToolExecutor`. Migrate by updating imports and type references.
- **Breaking:** Merged `build()` and `build_and_persist()` into a single `build()` that always persists artifacts. Migrate by removing calls to `build_and_persist()` and using `build()`.

## [0.1.5] - 2026-02-19

### Changed

- Populated `server_type` and `remote_endpoint` fields in MCP server config from deployment.
- Replaced inline validation with dedicated `RegistryValidator` methods for target resolution.
- Refactored the orchestrator to route server targets via a dedicated `TargetResolution` module.

## [0.1.4] - 2026-02-04

### Added

- `mcp_artifacts` table schema for persisting MCP tool execution artifacts.
- `McpArtifactRepository` with save, find, list, delete, and cleanup operations.
- `CreateMcpArtifact` and `McpArtifactRecord` data structs.
- `capabilities` module exposing MCP Apps UI extension helpers.
- `mcp_apps_ui_extension()` for experimental capabilities.
- `tool_ui_meta()` helper for UI metadata generation.

### Changed

- **Breaking:** `DatabaseSessionManager::new()` now takes `&DbPool` instead of an owned value. Migrate by passing a reference.
- **Breaking:** Renamed `UiMetadata::for_artifact()` to `for_static_template()`. Migrate by updating call sites.
- `UiMetadata::with_prefers_border()` is now `const fn`.
- UI metadata uses the static `/artifact-viewer` template path instead of per-artifact ID substitution.

### Removed

- **Breaking:** Removed `result_ui_meta()` helper. Migrate to static templates via `ui/notifications/tool-result`.
- **Breaking:** Removed `UiMetadata::to_result_meta()`. Migrate by relying on static templates.
- **Breaking:** Removed `ARTIFACT_ID_PLACEHOLDER` from `ui_renderer`. Migrate by using static template paths.

### Fixed

- Stale sessions are cleaned up and `SessionNeedsReconnect` is returned when the SSE channel closes mid-resume.
- Removed redundant `artifact_id.clone()` in `McpResponseBuilder::build()`.
- Replaced a redundant closure in UI metadata CSP conversion.
- Replaced `map().flatten()` with `and_then()` in the response builder.

## [0.1.2] - 2026-02-03

### Added

- `mcp_sessions` table for persisting MCP session state across server restarts.
- `McpSessionRepository` with CRUD operations for session persistence.
- `DatabaseSessionManagerError` enum with specific session error variants.

### Changed

- `DatabaseSessionManager` now uses a hybrid in-memory plus database persistence model.
- Registered the `mcp_sessions` schema in `McpExtension`.

### Fixed

- Eliminated the infinite token refresh loop after server restart by persisting MCP sessions to the database.
- `DatabaseSessionManager` now uses the `DbPool` parameter previously ignored.
- Session resumption returns `SessionNeedsReconnect` when the session exists in the database but not in memory.

## [0.1.1] - 2026-02-03

### Changed

- Replaced `unwrap_or_default()` with explicit `map_or_else` patterns in UI renderer templates.

### Fixed

- Cleanup now checks process existence before sending `SIGTERM` to avoid errors on already-terminated processes.

## [0.1.0] - 2026-02-02

### Changed

- First stable release aligning all workspace crates at version 0.1.0.

## [0.0.14] - 2026-01-27

### Added

- `UiMetadata::for_tool_definition()` factory for tool-specific UI metadata.
- `UiMetadata::to_tool_meta()` for generating tool metadata JSON.
- `UiMetadata::to_result_meta()` for generating result metadata with artifact ID substitution.

### Changed

- Added an `include` directive to `Cargo.toml` to support SQLx offline mode in published crates.

## [0.0.13] - 2026-01-27

### Added

- UI renderer module providing template-based HTML generation for artifacts.
- Renderers for Dashboard, Chart, Table, Form, List, Image, and Text artifacts.
- Asset loading via `include_str!` for CSS and JS files.
- CSP builder with configurable directives.

### Changed

- Moved inline CSS and JS to separate asset files.
- Brought the crate into clippy pedantic compliance.

## [0.0.3] - 2026-01-22

### Added

- Migration system infrastructure.

### Fixed

- Schema validation now handles VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed

- **Breaking:** Each domain crate now owns its SQL schemas via the `Extension` trait. Migrate by removing references to centralised loaders and registering schemas through `Extension`.
- Removed centralised module loaders from `systemprompt-loader`.

### Fixed

- Corrected `include_str!` paths that pointed outside the crate directory.
- Crate now compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added

- Initial release.
