# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.81.0] - 2026-11-12

### Changed

- Stored log fields and messages are scrubbed and size-capped.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `set_instance_id`, `instance_id`, `enqueue_background`, `dropped_log_entries` and `shutdown_database_logging` are removed; `init_logging`, `init_console_logging` and `init_console_logging_with_level` return a `LogSink`, and `LoggingRuntime::new(sink, Arc<SystemAdmin>)` pairs it with the platform owner. Migrate by going through `ctx.logging()`.
- **Breaking:** `attribution` (`install_log_attribution`, `platform_attribution`, `LogAttributionUnset`) is removed and `LogActor::platform(owner, trace_id)` is infallible. Migrate by `ctx.logging().platform_actor(trace_id)`.
- **Breaking:** `services::cli::ServiceStatus` is `StatusGlyph`, and `services::cli::table::truncate_to_width` is removed in favour of `systemprompt_models::text::truncate_with_ellipsis`.
- **Breaking:** `JsonEventFormat` and `FilterSystemFields` are no longer unit structs. Migrate by `JsonEventFormat::default()` and `FilterSystemFields::new()`.
- **Breaking:** `LoggingRepository::cleanup_old_logs` is removed. Migrate by calling `purge_before(cutoff, batch)` until a batch comes back short.
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.
- `LoggingRepository::cleanup_old_logs(older_than)` is `purge_before(cutoff, batch)` and `DurableOutbox::prune_processed_before(cutoff)` is `purge_processed_before(cutoff, batch)` with `count_processed_before`; both delete in bounded batches. Migrate by passing a batch size and looping until a call returns 0.

### Changed

- A log row whose stored level, metadata or context id does not decode returns `LoggingError::Repository(RepositoryError::Decode)` instead of an `Info` row with the field dropped.
- An entry enqueued before the database sink attaches counts toward `LogSink::dropped_entries`.
- `CliService::json_string` is the one pretty-JSON sink for CLI display and files.

## [0.71.0] - 2026-10-21

### Fixed

- The logs trigger queues a `system:scheduler:*` row for the trace facts projection only when it is an `ERROR`; migration 012 drops the backlog keys and fact rows of non-error scheduler ticks.

## [0.70.0] - 2026-10-18

### Added

- `observability.log_format: json` writes JSON log lines.

## [0.66.0] - 2026-10-13

### Added

- **Link-click facts.** `analytics_events.target_url` and `is_external` are stamped from `event_data` by a statement trigger on insert (schema `analytics_event_link_facts.sql`), with a partial index on link clicks. Migration 011 adds the columns and queues existing link clicks for `refresh_analytics_event_link_facts`, drained by the `analytics_event_link_facts_rollup` job.
- **`log_rollup_hourly` counters.** Log rows counted per UTC hour, level and module with first/last timestamps, added by a statement trigger in the writer's insert; a delete queues its hours for `refresh_log_rollup_hourly`. `trace_facts_logs(keys)` and the logs statement triggers feed the `trace_facts` projection. Migration 010 adds the table and queues every existing hour and logged trace.

## [0.63.0] - 2026-10-07

### Breaking

- **Breaking:** `init_logging`, `DatabaseLayer::new` and `ProxyDatabaseLayer::attach` take `&DbPool`. Migrate by passing a reference.
- **Breaking:** `services::cli::DisplayUtils` is replaced by the free functions `services::cli::display::{message, section_header, subsection_header}`.
- **Breaking:** `LoggingError::PoolUnavailable` is removed (never produced).

### Added

- An `OwnerReassignment` for `logs` and `analytics_events`, so an account merge moves this crate's rows itself.

### Changed

- The batch writer belongs to a `LogWriterHandle` whose `shutdown()` flushes buffered and queued entries; the API drain awaits it.
- The batch log insert lives in the logging repository.
- Error variants keep their cause as a `#[source]`.

## [0.60.0] - 2026-09-23

### Breaking

- **Breaking:** `services::retention` (`RetentionScheduler`, `RetentionPolicy`, `RetentionConfig`) is removed — it was never constructed and duplicated the scheduler's `database_cleanup` — along with `LoggingError::Scheduler` and the `tokio-cron-scheduler` dependency.

### Removed

- Migration `009_retire_reporting_capture` drops the reporting capture triggers and `reporting_source_analytics_events` view on `analytics_events`, and `lock_logging_reporting_sources`.

## [0.59.0] - 2026-09-22

### Changed

- The `logs` writer inserts a whole flush in one statement, which is what turns N capture-trigger firings into one now that reporting capture is statement-level.

### Removed

- The `logs` reporting projection (migration `007_drop_logs_projection`). It was the bulk of every baseline rebuild and one outbox fact per log line, for a single reader: agent top errors now group on `analytics_report_agent_tasks.error_message`.

### Fixed

- `logs.level` no longer carries the same CHECK twice on an established database (migration `008_drop_duplicate_level_check`).

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `LoggingRepository::delete_orphaned_logs`/`count_orphaned_logs` are replaced by `distinct_log_user_ids`, `delete_logs_for_users` and `count_logs_for_users`; the orphan set is computed by the caller against the users domain, so this crate no longer reads `users`.
- **Breaking:** the `trace` module (`TraceQueryService`, `AiTraceService` and their result types) moves to `systemprompt_runtime::trace`; it compiled SQL over agent, AI and MCP tables that this crate does not own. `LoggingError::TaskNotFound` is no longer raised here.
- **Breaking:** `LoggingRepository` persists only: `with_terminal`/`with_database` are removed and `log` always writes the `logs` row. The stdout echo that bypassed `tracing` is gone.

### Added

- `LoggingRepository::delete_orphaned_logs`/`count_orphaned_logs` (moved from the database crate's `CleanupRepository`).
- `LoggingRepository` implements `systemprompt_traits::AnalyticsEventStore` (analytics-event ingestion and behavioural event lookups moved from the analytics domain); the extension installs `reporting_capture.sql` / `reporting_privacy.sql` (migration 006) for the `logs` and `analytics_events` reporting sources.

### Changed

- A failed write to a CLI display sink (stdout/stderr) is reported through `tracing::warn!` with the sink name; a closed downstream pipe is ignored.

## [0.48.0] - 2026-09-08

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.47.0] - 2026-09-06

### Breaking

- **Breaking:** `AiRequestListItem` and `AuditLookupResult` gain `reasoning_tokens: Option<i32>`. Struct literals need the new field; the queries populate it from the `ai_requests` column added in this release. The column is nullable so rows written before it keep their meaning — "not recorded", not "zero" — and reasoning is already inside `output_tokens`, so nothing about cost changes.

### Added

- `infra logs audit <id>` reports `reasoning_tokens`, and `infra logs request list` renders it as a share of the output figure — `27/200(194r)` — because it is inside `output_tokens`, not beside it. The thinking share of a turn was counted at the wire and then died at the gateway audit, so reasoning spend was invisible everywhere cost is read.
## [0.45.0] - 2026-09-03

### Removed

- `RequestSpan` and `RequestSpanBuilder`. The request span is opened by the API's context middleware from a resolved `RequestContext`; nothing else built one.

## [0.44.0] - 2026-09-02

### Added

- Every log line is stamped with the replica's `instance=`, and `logs` rows carry the instance id, so a line from a multi-replica deployment says which node produced it.
- `sanitize` is a public module, and `redact_argv` redacts a command line for logging: inline `--flag=value` pairs, the element following a sensitive flag, and any argument holding a URL with embedded credentials. The admin CLI gateway logs the argv it forwards, and that argv can carry a secret as a bare positional.

### Fixed

- `sanitize::is_redacted` classifies a field whose name ends in `_key` or `-key`. It matched `api_key` and `apikey` but not `gemini_key`, so provider-key fields were logged in full.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `AiRequestListItem` gains `cache_read_tokens` and `cache_creation_tokens`; `AuditLookupResult` gains those two plus `status` and `error_message`. Struct literals need the new fields; the queries populate them from the existing `ai_requests` columns.

### Changed

- `list_traces` with `include_system` unset also excludes zero-content traces (no AI requests, no MCP calls, no agent). Bridge housekeeping endpoints mint a log-only trace every few seconds per connected bridge; `TraceListFilter::include_system` remains the escape hatch.

## [0.25.0] - 2026-07-27

### Added

- `render_service_table_into` renders the service-status table into any `std::io::Write`, so its frame geometry can be asserted. `render_service_table` is now a thin wrapper that writes to stdout.

### Fixed

- `AiRequestInfo::provider` and `AiRequestInfo::model` are `Option<String>`, and trace output renders `-` for a request that was rejected before routing resolved either. They previously could not represent such a row at all.
- Integer and boolean fields are no longer redacted by name in either log sink. Redaction matched the substring `token` against the field name with no type check, so a `u64` delete count named `oauth_tokens` was recorded as the string `"[REDACTED]"` — losing the value and changing the field's JSON type. String and debug fields are unaffected.
- The services table renders a square frame. Its width constant was two characters wider than a row's true interior, so the top border overhung every line beneath it and the title row's right edge landed a character short of both. The status column is also padded before it is styled — padding a string that already carried ANSI escapes counted the escape bytes as content and collapsed the column — and the `Port` heading is right-justified to match its values.

## [0.24.0] - 2026-07-26

### Added

- `AiRequestListItem` and `AiRequestDetail` carry the caller's `user_id` (typed `UserId`) along with `actor_kind` and `actor_id`, all read from the columns `ai_requests` already stores. The `infra logs request` read path was the only query module in `trace/` that dropped identity at the SQL boundary.
- `AiRequestFilter::with_user` filters a listing to one user id (exact match, served by the existing `(user_id, created_at)` index).

### Changed

- **Breaking:** `TraceQueryService::list_ai_requests` takes a single `&AiRequestFilter` instead of four positional arguments, matching `list_traces` and `list_tool_executions`. Migrate by building the filter: `AiRequestFilter::new(limit).with_model(pattern)`.

## [0.23.0] - 2026-07-23

### Added

- `LogThrottle`, an interval-based gate for repeated hot-path log emissions.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.20.0] - 2026-07-15

### Removed

- The interactive prompt/summary display stack (`Prompts`, `PromptBuilder`, `QuickPrompts`, `ModuleDisplay`, `BatchModuleOperations`, `ValidationSummary`/`OperationResult`/`ProgressSummary`) and the `dialoguer` dependency; nothing in this repo or any downstream consumer used them.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.
- The trace query surface exposes typed trace and AI-request identifiers, and the `LogService` implementation follows the renamed trait lookups: `list_recent` / `find_by_id` (were `get_recent` / `get_by_id`).

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

### Changed

- Over-long functions were split into focused helpers to satisfy the workspace's 75-line function ceiling. No behavioural or API change.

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

### Changed
- Workspace-aligned release. Logging surface unchanged; structured fields on the new replica-identity, outbox, and scheduler advisory-lock log sites follow the existing `tracing` conventions.

## [0.9.2] - 2026-05-14

### Changed
- Normalised CHANGELOG to the workspace consumer-facing format.

## [0.1.21] - 2026-04-01

### Changed
- Replaced `OnceLock`-based subscriber initialisation with `ProxyDatabaseLayer` so `init_logging` and `init_console_logging` compose in any order.
- Unified subscriber setup behind `ensure_subscriber` so both init paths register the same registry with fmt and proxy layers.
- Extracted span and event field helpers into `layer/proxy`.

### Fixed
- Surface errors from `DatabaseLayer::flush` instead of dropping them when the `logs` table is missing.

## [0.1.18] - 2026-03-27

### Changed
- Upgraded to the Rust 2024 edition.
- Simplified field extraction in the tracing visitor.

## [0.1.2] - 2026-02-03

### Changed
- Switched trace queries to `cost_microdollars` for cost tracking.
- Regenerated the SQLx offline query cache.

## [0.1.0] - 2026-02-02

### Changed
- First stable release at workspace-aligned `0.1.0`.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace alignment.

## [0.0.11] - 2026-01-26

### Added
- `CliService::profile_banner` for printing the active profile to stderr.
- Error messages are now attached to MCP execution trace events for failed tool calls.

### Changed
- Tightened CLI service output and prompt handling.

## [0.0.3] - 2026-01-22

### Changed
- Marked the logging extension as required via `Extension::is_required`.

## [0.0.2] - 2026-01-22

### Changed
- Moved schema registration to the per-crate `Extension` trait and dropped the centralised loaders in `systemprompt-loader`.

### Fixed
- Corrected `include_str!` paths so the crate builds standalone from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
