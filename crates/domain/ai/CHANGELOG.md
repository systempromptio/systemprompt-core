# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Breaking

- `AiRequestRepository::admit` takes `&AdmissionWrite`, and `AdmissionWrite` gains `message_chain`. Migrate by passing a reference and adding the field.

### Fixed

- A request stores only the messages it adds to its conversation. `ai_requests` records `history_request_id`, `history_len` and `message_chain_hash`, and `ai_request_history()` rebuilds a request's full message list for every reader.

## [0.87.0] - 2026-11-24

### Fixed

- Text and JSON carrying a NUL are stored with U+FFFD in its place. PostgreSQL refuses a NUL in `text` and `jsonb`, so a prompt, response, tool call, tool catalog, safety excerpt or error message that carried one failed the write that recorded it, the settlement of a completed request included.

## [0.84.0] - 2026-11-20

### Fixed

- `AiService::generate_with_tools` and `execute_tools` materialise the request's context as the user's before the tool calls go out (`RequestStorage::materialize_context`).

## [0.83.0] - 2026-11-17

### Breaking

- `ProviderClient::generate_stream` and `generate_with_tools_stream` return `EventStream`, a stream of `systemprompt_wire::canonical::CanonicalEvent`, instead of `StreamChunk`. Migrate an implementation by yielding canonical events; `canonical_bridge::event_to_chunk` projects one to its text chunk.
- `GenerationParams` and `SynthesisParams` gain the `reasoning` field, `RequestError` gains `ThinkingBudgetTooLarge`, and the Gemini `ToolRequestParams` and `ToolResultParams` gain `reasoning`. Migrate by building through the constructors or setting `reasoning: None`, and by adding the match arm.
- `canonical_bridge::event_to_chunk` yields a chunk for a text delta only and no longer yields `StreamChunk::Usage`.

### Added

- `AiService::generate_events_stream(&AiRequest)` returns the provider's full canonical event stream under the same audit row and cost accounting as `generate_stream`, offering the request's tools when it carries any; the audit row records the tool calls the stream carried.
- `canonical_bridge::finish_reason` maps a canonical stop reason to the finish-reason string.
- `GenerationParams::from_request` carries a request's sampling and reasoning to the provider, and `CanonicalBuild::with_reasoning` lets an explicit `ReasoningParams` take precedence over the per-model default, on the Gemini tool call and the synthesis turn as on every other call.
- Tool-use, tool-result and thinking message parts map to the matching canonical blocks; thinking and tool-result parts are placed ahead of the message's own text.

## [0.81.0] - 2026-11-12

### Breaking

- `AiServiceProviders.secrets`, `ProviderClients::build`, `ImageProviderFactory::from_catalog` and `UpstreamTarget::from_secrets` take a `SecretLookup`, and `AiService::new` takes `&AiRequestRepositories`. Migrate by passing the `SecretsService` and `AiRepositories::request_audit()`.
- `UpstreamTargetError` gains `CallerCredential`, and `SettleCompletion` gains `usage_source`. Migrate by adding the match arms and fields.

### Added

- `PresentedCredential` and caller-credential upstream targets; Vertex AI calls can authenticate as the runtime's workload identity.

### Fixed

- Concurrent settles of one completion record the turn once.

## [0.78.0] - 2026-11-04

### Breaking

- **Breaking:** `ProviderError` gains `EmbeddingCountMismatch` and `EmbeddingIndexInvalid`, and `ProviderCapability` gains `Embeddings`. Migrate exhaustive matches by adding the arms.

### Added

- Text embeddings on the provider surface. `ProviderClient::supports_embeddings` and `ProviderClient::embed` (default: `RoutingError::CapabilityUnsupported { capability: Embeddings }`) are implemented for OpenAI-shaped endpoints (`POST /embeddings`) and Gemini on both hostings (Vertex `:predict`, public `:batchEmbedContents`), and delegated through `ResilientProvider`.
- `AiService::embed` routes by the catalog like chat, refuses an unpriced model (`UnknownModel`) and returns `Embedded { response, provider, cost_microdollars, latency_ms }`. It writes no `ai_requests` row.
- Requests go upstream in provider-sized batches (OpenAI 2048 inputs, Vertex 250, Gemini 100; `services::providers::embedding_batches`) joined in input order; empty `inputs` answer without a call.
- A reply with no usage block is priced from the gateway's text estimate and marked `EmbeddingUsage::estimated`. An OpenAI `data[]` index out of range or repeated is `ProviderError::EmbeddingIndexInvalid`.

## [0.77.0] - 2026-11-01

### Breaking

- **Breaking:** `AdmissionWrite` gains `memory_recall: Option<&str>`. Migrate struct literals by adding `memory_recall: None`.

### Added

- The `ai_requests.memory_recall` column and `AiRequestRepository::update_memory_recall`, recording what gateway recall did for a request.

## [0.73.0] - 2026-10-25

### Breaking

- `AiGatewayPolicyRepository::{list_all_on, upsert_on, delete_on}` and `GatewayPolicyWrite` replace `upsert`, `list_all_names` and `delete_by_name`.
- `AiService::new(catalog: Arc<ResolvedCatalog>, &AiConfig, AiServiceProviders, &AiRepositories)` replaces the `ProviderRegistry` + `ai.providers` constructor. Clients are built per endpoint (`ProviderClients`, keyed `provider/endpoint`) for every enabled provider with a deployment and a usable platform credential; resilience is the endpoint's effective value and web search the provider's `google_search_enabled`. A request resolves its model through the catalog's enabled deployments in failover order. The default provider and model are `gateway.default_model`'s first served deployment; `health_check` keys are `provider_<provider>/<endpoint>`.
- `UpstreamTarget::resolve(&ResolvedCatalog, &ResolvedHop, secret)`, `resolve_personal(EndpointBinding, key, user)`, `bind(EndpointBinding, secret, TokenCacheKey)` and `from_secrets(EndpointBinding)`: wire, URL, hosting and betas from the endpoint, headers and user agent from the provider, the token cache key from the credential. `UpstreamTargetError` variants name the endpoint ref and credential id; `UserCredentialProvider` is `PersonalCredential`, and `UnknownEndpoint` is new.
- Personal keys are stored per catalog credential: `user_provider_credentials.credential` replaces `provider` (base schema; migration `051_catalog_credentials.sql`, a metadata-only rename on a small table). `UserProviderCredentialRepository::{set_key, find_key, delete_key}` take a `CredentialId`; `UserProviderCredentialMeta.credential` replaces `.provider`. `PersonalKeyRequest.credential` replaces `.provider`.
- `personal_credentials` / `personal_credential` / `credential_endpoints` / `credential_label` replace `personal_providers` / `personal_provider` / `credential_siblings` / `provider_label`; `PersonalKeyError::NotPersonalCredential` replaces `NotPersonalProvider` and `Unverified.credential` replaces `.provider`. `verify_personal_key` probes every endpoint of every enabled provider naming the credential; any rejection rejects the key.
- Provider clients take `ServedModel` (catalog id, upstream name, final deployment price) instead of `ProviderModel`; `served_models_on` and `upstream_model_in` are in `services::providers`.
- `ImageProviderParams { catalog, hop, target }` replaces `{ entry, policy, target }`; `ImageProviderFactory::from_catalog` builds `ai.default_image_model`'s first enabled image-capable deployment with a platform credential.
- `ConfigValidator::validate(&AiConfig, &ResolvedCatalog, &ProviderClients, &[WithheldEndpoint])`; `AiConfigError::{NoDefaultModel, DefaultModelNoConnectivity}` replace `DefaultProviderNotEnabled` / `DefaultProviderNoConnectivity`.
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.
- `AiRequestRepository::update_served_provider(id, provider)` is `update_served_hop(id, ServedHop)` and `AdmissionWrite.served_provider` is `served_hop: Option<ServedHop>`, so the request row records the catalog credential and endpoint that served it. `RequestStorage::new` takes a trailing `session_ttl_seconds`. `ProviderCapability` gains `BatchImageGeneration`; exhaustive matches need an arm. Migrate by building a `ServedHop` from the resolved hop and passing the session TTL from `AiServiceProviders::session_ttl_seconds`.

### Added

- `AiGatewayPolicyRepository::find_plane_applied`.
- `BillingSource::{from_kind, of}` derives `ai_requests.billing_source` from the catalog credential kind (`personal` is `user_key`).
- Migration `051_catalog_credentials.sql`: renames `user_provider_credentials.provider` and its unique constraint, adds nullable `ai_requests.credential` and `endpoint`, creates `ai_catalog_legacy_map`. Locks on a 100M-row `ai_requests`: each ADD COLUMN is catalog-only (nullable, no default), ACCESS EXCLUSIVE for milliseconds, no rewrite, no scan; the rename is catalog-only on a small table. Existing rows are backfilled by `config migrate --data` in bounded batches, never in the migration.
- `AiRequestRecord.hop: Option<CatalogHop>` (written to `credential`/`endpoint` on insert); `AiRequestRepository::update_served_hop(ServedHop)` replaces `update_served_provider`; `AdmissionWrite.served_hop` replaces `served_provider`.
- `CatalogMigrationRepository` (`upsert_legacy_map`, `update_personal_keys`, `update_audit_batch`, `update_served_audit_batch`) for `config migrate --data`.
- `ai_gateway_policies` carries `source` (closed vocabulary, CHECK), `changed_by`, `changed_at` and `reason`, stamped by `sp_stamp_change()`, and bumps `config_version` (`config:gateway_policies`). Migration `050_ai_gateway_policies_change_provenance` (with down): catalog-only `ADD COLUMN`s; the CHECK is added `NOT VALID` and validated under SHARE UPDATE EXCLUSIVE. `ai_requests` is untouched.

### Fixed

- Migration 052 runs its `synthetic` to `traffic` re-class only where the `synthetic` column exists, so it applies on schemas laid down before ai 040.
- Endpoints sharing one personal credential share one cached token; `UpstreamTarget::cache_key()` exposes the key.

## [0.72.1] - 2026-10-22

### Changed

- `personal_providers` lists only the entries that take their own personal key, so a provider sharing another entry's key is not offered for a second key.

## [0.71.0] - 2026-10-21

### Added

- `user_provider_credentials` (migration 044) holds each member's sealed personal key; `UserProviderCredentialRepository` sets, finds, lists and deletes them.
- `store_personal_key` (taking a `PersonalKeyRequest`), `personal_providers`, `personal_provider` and `provider_label`: a key is verified against `/models`, or a one-token completion where the upstream has none (`401`/`403` rejects it), then sealed and stored.
- `AiRequestRepository::update_billing_source`; `ai_usage_rollup_hourly` carries `user_key_request_count`, `user_key_tokens` and `user_key_cost_microdollars`, and migration 045 queues every hour holding a personal-key request for a rebuild.
- `QuotaUsageRepository` reads a subject's window usage summed across shards.
- `UpstreamCall::with_user_agent` / `with_forward_headers` and `UpstreamTarget::resolve_personal`.

### Changed

- **Breaking:** `AiRepositories` gains `quota_usage` and `user_provider_credentials`.
- The in-process `AiService` skips a `credential: user` provider at boot.

## [0.70.0] - 2026-10-18

### Added

- ai migrations `042_quota_bucket_shards` and `043_quota_bucket_shards_contract`; the latter is `@compat: breaking`.

### Changed

- **Breaking:** the `ai_quota_buckets` unique key includes `shard`, and `IncrementParams` gains `shard`.
- Tool catalogues are filed with `ON CONFLICT DO NOTHING`, so admission no longer locks the shared catalogue row.
- Thought signatures for a request are looked up in one query.

## [0.66.0] - 2026-10-13

### Added

- **Trace facts feed.** `trace_facts_ai(keys)` and statement triggers on `ai_requests` (insert, update, delete) queue traces for the `trace_facts` projection. Migration 039 queues the traces of existing requests.
- `ai_usage_rollup_hourly(bucket, user_id, provider, model, agent_name, synthetic)` with additive request, token, cost, latency and cache-hit measures, kept current by statement triggers on `ai_requests` (insert adds, delete subtracts, update moves changed rows). `agent_name` is the request's task agent at write time; absent dimensions are `''`. `refresh_ai_usage_rollup_hourly(keys)` rebuilds whole UTC hours; migration 040 queues every pre-existing hour for the scheduler's `backfill_rollups` job.
- `ai_requests.has_offered_tools`: whether the request offered the model client tools, stamped by the request's owner in the writing transaction (the gateway admission at insert, the offered-tools upsert for writers that store the tools after the row), so a reader no longer joins `ai_request_payloads` to ask. Migration 041 adds the column and queues the requests that predate it for `refresh_ai_request_tool_flag(keys)` (schema `ai_request_tool_flag.sql`); NULL means not yet projected.

### Changed

- `SettleCompletion` gains `next_message_sequence: Option<i32>`; the assistant row is inserted with that number instead of `MAX(sequence_number) + 1` over `ai_request_messages`. `None` skips the row with a warning.
- `tool_call_ledger.is_builtin` reads the execution's stored `is_builtin`, which excludes `mcp__` tools a vantage point reported under its own name. The view gains `input_summary` and `artifact_kind` from the same row. Executed rows not yet projected show NULL.

## [0.65.0] - 2026-10-09

### Changed

- `AiRequestRepository::admit` writes a request's admission (request row and attributions, client evidence, payload and offered tools, messages, route match, served provider, system-prompt override, prepared-body digest, request-phase safety findings and the governance decision) in one transaction; best-effort fields stay best-effort under savepoints.
- `AiQuotaBucketRepository::increment_many` writes every window's bucket in one `INSERT ... SELECT FROM UNNEST ... ON CONFLICT`, locking rows in `(subject_kind, subject_id, window_seconds, window_start)` order; windows sharing a bucket merge into one row.
- Request messages and safety findings are written with one `INSERT ... SELECT FROM UNNEST` each (`AiRequestRepository::insert_messages`, `AiSafetyFindingRepository::insert_many`).

### Breaking

- `repository::{AdmissionWrite, PreparedDigest}` and `RequestMessageRow` are new.

## [0.63.0] - 2026-10-07

### Breaking

- The gateway-policy spec, its YAML loader and ingestion, and the safety-scanner, route-selector and system-prompt-override extension contracts move from `systemprompt_ai` (its `services::gateway` module and root re-exports) to the `systemprompt_gateway` root under the same names (`GatewayPolicySpec`, `GatewayPolicyIngestionService`, `load_gateway_policies_from_yaml`, `SafetyConfig`, `SafetyScanner`, `RouteSelector`, `SystemPromptOverride`, the `register_*!` macros, …). `AiGatewayPolicyRepository` and `GatewayPolicyRow` stay in `systemprompt_ai::repository`. Migrate by importing from `systemprompt_gateway` (`systemprompt::gateway` through the facade).
- `AiRequestRecord` gains `attribution: RequestAttribution`, set with the builder's `.attribution(..)` (default `RequestAttribution::none()`); `insert_with_id` writes the request row and its `ai_request_attributions` rows in one transaction.
- `systemprompt_ai::models::providers::gemini::*` is removed; the image-generation provider uses `systemprompt_wire::gemini`. An image request without search grounding omits `tools` instead of sending `"tools": null`. Migrate by importing from `systemprompt_wire::gemini`.
- `AiError::Internal` is removed; match `ProviderNotFound`, `ProviderDisabled`, `CapabilityUnsupported`, `NoProviderWithCapability` or `Config(AiConfigError)`. `ImageService::find_generated_image` and `delete_image` take `&FileId`.
- The vendor-level `services::providers::AiProvider` trait is renamed `ProviderClient`; `ProviderFactory::create`, `ResilientProvider::new`, `ConfigValidator` and `SynthesisParams` take `dyn ProviderClient`.
- `TraceQueryService::new` and `AiTraceService::new` take a `TraceRepository` (`TraceRepository::new(pool)`).
- Provider wire codecs are imported from `systemprompt-wire` and the services manifest from `systemprompt-manifest` instead of `systemprompt-models`.
- Agent, server, service, tool and request identities are typed across the service and repository APIs.

### Added

- Migration `038_ai_request_attributions`: the `ai_request_attributions` table (`dimension`, `value`, `source`) and `ai_requests.api_key_id`; `AiRequestRepository::attributions_for`. The migration declares its measured cost and supersedes its earlier checksum, so a database that applied the unannotated file transitions without re-executing it.
- `repository::{AiUsageAnomalyRepository, HourlyUsageProfile}` for the hourly `usage_anomaly_scan` job.
- `AiRequestRepository` implements the shared `ToolCallIntentClaims` trait, through which the MCP domain claims tool-call intents.

### Changed

- Errors carry their sources onto the one `RepositoryError` model; Gemini `db_pool` and `as_any` are dropped, and `supports_structured_output` defaults to `false`.

### Fixed

- A beta the gateway does not forward takes its body field with it (`BETA_GATED_FIELDS`), so a Vertex provider no longer refuses `context_management` sent alongside a dropped `anthropic-beta`.

### Removed

- `systemprompt_ai::ToolResultFormatter` (use `systemprompt_models::ToolResultFormatter`) and the re-exports `systemprompt_ai::{AiProvider, DynAiProvider}` (import from `systemprompt_models::ai`).
- `services/structured_output/` and dead provider code with no callers.

## [0.61.0] - 2026-09-23

### Breaking

- **Breaking:** `UpstreamTarget::provider` returns `&ProviderId` instead of `&str`. Migrate by calling `as_str()` where a string is needed.
- **Breaking:** `UpstreamTarget::api_key`, `UpstreamCall::api_key`, `UpstreamCall::bearer` and the provider clients' `new(api_key)` and `with_endpoint(api_key, endpoint)` are removed, so an upstream is built only from a catalog `ProviderEntry`. Migrate by resolving the entry with `UpstreamTarget::resolve` or `UpstreamTarget::from_secrets` and passing the target to `with_target`.

### Added

- `UpstreamCall::with_accepted_betas`.
- `UpstreamTargetError::ApiKeyOnVertex`: a Vertex-hosted provider on any wire but Gemini whose secret is an API key is refused at resolve, so it is withheld at boot instead of failing every request with 401.

### Changed

- A forwarded `anthropic-beta` header is narrowed to the provider's `accepted_betas`, and dropped on Vertex AI when none are declared, since Vertex rejects a beta it does not support.

## [0.60.0] - 2026-09-23

### Removed

- Migration `037_retire_reporting_capture` drops the reporting capture triggers and `reporting_source_*` views on `ai_requests` (with `lock_ai_reporting_sources` and `reporting_request_is_retained`); `reporting_capture.sql` and `reporting_privacy.sql` leave the declarative schema.

### Changed

- The `message_count` statement triggers on `ai_request_messages` (`sp_ai_request_message_count`) move to their own schema file, `ai_request_message_count.sql`; `ai_requests.message_count` is maintained exactly as before.

### Breaking

- `ProviderClientParams` replaces `wire`, `endpoint` and `api_key` with `target: UpstreamTarget`; `ImageProviderParams.api_key` is `target`. Build one with `UpstreamTarget::from_secrets(entry)`.

### Added

- `services::upstream` (`UpstreamTarget`, `UpstreamCall`, `UpstreamTargetError`, re-exported from the crate root): a catalog `ProviderEntry` and its secret resolved into a parsed credential, an endpoint filled from the credential's scope and the hosting; `UpstreamTarget::call` mints the auth header per request from the shared token cache. The gateway's outbound adapters send through the same type.
- `AnthropicProvider`, `OpenAiProvider`, `GeminiProvider`, `GeminiImageProvider` and `OpenAiImageProvider` gain `with_target`.
- `AiError::Upstream`, mapped to `AiInferenceError::Configuration`.

### Fixed

- A provider whose secret is a Google service account authenticates with an OAuth bearer and has `{project}` filled; it was sent the raw secret as `x-goog-api-key` against the unfilled endpoint, so no Vertex provider (Gemini, Model-as-a-Service, Claude) was reachable in-process.
- A provider whose credential cannot be resolved (missing secret, malformed service account, unfillable endpoint) is withheld at boot and reported in `missing_env_vars`.
- Requests send the catalog `upstream_model` (with `[1m]` stripped) instead of the requested alias.
- An `openai-responses` provider is posted a Responses body on `/responses`; it was posted a Chat Completions body on `/chat/completions`.
- A provider's `extra_headers` are sent.
- Anthropic streaming uses the shared `wire::anthropic::sse_to_canonical_events` framing.

## [0.59.0] - 2026-09-22

### Breaking

- **Breaking:** `SettlementOutcome::Failed` carries a `SettledFailure` — the usage the stream tap observed, priced the way a completion is — instead of only an error string. The failed-path UPDATE writes the token columns, cost and latencies only when usage was actually seen. 34 production requests that ended "stream ended without stop event" were recorded at zero, and every cost view, quota bucket and rollup counted them as free.

### Added

- `ai_tool_catalogs(sha256, tools)`: `ai_request_payloads.offered_tools` / `prepared_tools` become `offered_tools_sha256` / `prepared_tools_sha256` digests into it (migration `033`), keyed by the sha256 of the canonical JSONB text so the backfill and the runtime writer agree. One instance held 4,392 copies of 152 distinct lists, 433 MB. A probe (`max_tokens <= 1`) keeps its digest and excerpt but not its body.
- `ai_requests.message_count`, maintained by a statement trigger over `ai_request_messages`, so gateway session message counts survive the removal of that table's reporting projection.

### Fixed

- Migration `033` survives a re-run after a partial apply. Its backfill names `offered_tools` and `prepared_tools`, which the migration's own last statement drops, and Postgres resolves column names at plan time, before any `WHERE` guard can skip the statement — so a database that reached the end state without recording the tracking row failed the whole migration on `column offered_tools does not exist`. The three backfill statements now run through `EXECUTE` inside a guard that returns early when the columns are gone.
- Migration `035` recovers `user_sessions.ai_request_count`, `total_tokens_used` and `total_ai_cost_microdollars` from `ai_requests`, the ledger those counters summarise; the gateway never incremented them, so all 105 sessions with AI requests on one production dump sat at their defaults.
- Migration `034` re-derives `client_kind` / `wire_protocol` for every `ai_request_client_evidence` row whose body was retained, and widens the `native_marker` CHECK for the re-cut Claude markers.
- The committed sqlx offline cache was missing the query the failure-settlement path issues. The failed-path UPDATE was changed to write the token and cost columns without the cache being regenerated, so the old entry was orphaned and the new query had none, and the crate did not build offline from the registry.

### Removed

- Four prefix-duplicate indexes on `ai_requests` and the rest of the ai plane's prefix duplicates, each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.58.0] - 2026-09-21

### Changed

- Canonical provider requests carry top-level cache-control metadata through the domain bridge for provider-native prompt caching.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** `AiRequestPayloadRepository::upsert_prepared_sha256` is `upsert_prepared(ai_request_id, sha256, tools: Option<&Value>)`; `AiRequestPayload` gains `prepared_tools`.

### Added

- `ai_requests.served_provider` (TEXT, migration `029_ai_requests_served_provider`): the provider that actually served a gateway request when a route failed over; NULL when the primary served. `AiRequestRepository::update_served_provider`.
- `ai_request_payloads.prepared_tools` (JSONB, migration `030_prepared_tools`): the exact `tools` array of the prepared body the gateway sent upstream, in the provider's wire shape, beside `prepared_body_sha256`. `AiRequestPayloadRepository::find_prepared` returns `PreparedPayload { prepared_body_sha256, prepared_tools }` from the read pool.
- `ai_requests.finish_reason` (migration `028_ai_requests_finish_reason`): the upstream's own terminal reason (Gemini `STOP`/`MAX_TOKENS`/`SAFETY`/`MALFORMED_FUNCTION_CALL`, OpenAI `content_filter`, Anthropic `refusal`) beside the normalised status; the settlement journal carries it to the row.
- `RequestKind::Utility`: inference made as a job actor (`ActorKind::Job`) is recorded with `request_kind = utility`.
- The `tool_call_ledger` view joins intent (`ai_request_tool_calls`), execution (`mcp_tool_executions`) and result (`mcp_artifacts`); `find_tool_call_by_ai_id` reads one intent by its `ai_tool_call_id`.

## [0.54.0] - 2026-09-16

### Breaking

- **Breaking:** `AiRequestRecord::builder` / `AiRequestRecordBuilder::new` require a `RequestOrigin`; `AiRequestRecord.origin` and `AiRequest.{client_kind,wire_protocol}` are new fields. Internal producers pass `RequestOrigin::INTERNAL`.
- **Breaking:** `AiRequest` gains `client_attestation`; `insert_with_id` binds it from `RequestOrigin::attestation`.

### Added

- `ai_requests.client_kind` and `ai_requests.wire_protocol` (`NOT NULL`, CHECK-constrained, `DEFAULT 'unknown'` for the deploy window) with migration `026_ai_requests_client_origin` and its down file; `ClientKind`, `InboundWireProtocol` and `RequestOrigin` are re-exported from `models`.
- `ai_requests.client_attestation` (`NOT NULL`, CHECK-constrained, `DEFAULT 'unknown'`), `client_kind` value `pi`, and the `ai_request_client_evidence` table (one row per request, cascade-deleted) with migration `027_ai_request_client_attestation` and its down file. `AiRequestClientEvidenceRepository` upserts (write pool) and reads (read pool) the evidence; `ClientAttestation`, `ClientEvidence` and `NativeMarker` are re-exported from `models`.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `services::providers::AiProvider::get_pricing` and `catalog_pricing` return `Option<ModelPricing>`; a model the catalogue does not price is `AiError::UnknownModel` at request time (streaming, planning, generation, tool execution) instead of being billed at zero. Migrate provider impls by returning `catalog_pricing(..)` directly.
- **Breaking:** `ImageProvider::cost_per_image_cents(model)` is a trait method; `ImageStorage::save_base64_image` returns `StoredImage { id, public_url, size_bytes }`.
- **Breaking:** `ResponseSynthesizer::synthesize_or_fallback` returns `SynthesisOutcome { content, provider_calls }` so the calling service audits and bills every synthesis call; the synthesizer never writes an audit row itself.
- **Breaking:** `AiRequestRepository::insert_with_id` returns `RepositoryError::AlreadyExists(id)` when the id is already present instead of `Ok(id)`; `RepositoryError::AlreadyExists` is a new variant.
- **Breaking:** the Gemini provider's `tool_mapper` field is gone; a `ToolNameMapper` is built per request.

### Added

- `AiRequestRepository` implements `systemprompt_traits::AiRequestTrace`, the owner-scoped read seam (sampling and recorded usage) other domains use instead of querying `ai_requests*` directly.
- `repository::AiOwnerReassignment` implements `systemprompt_traits::OwnerReassignment` over `ai_requests`, `ai_quota_buckets` (merged buckets are dropped) and `ai_gateway_thought_signatures`.
- `services::providers::AiProvider::is_available` — `ResilientProvider` reports its circuit-breaker state, and `AiService::health_check` reports it instead of `true` for every registered provider.
- `AiError::UnknownModel`.
- `AiError::ToolDiscovery` — `ToolDiscovery::discover_tools` fails when the tool inventory is incomplete (a server could not be listed) instead of planning against a partial tool set.
- Migration 024 adds `ai_requests.accounting_failed_at` / `accounting_error`; `AiRequestRepository::mark_accounting_failed` retains a bounded diagnostic and a later completion settles the row `failed` instead of `completed`, so an accounting failure never replaces settled spend.
- The extension installs `reporting_capture.sql` / `reporting_privacy.sql` (migration 025): the `reporting_source_ai_requests` / `reporting_source_ai_request_messages` views and transactional capture triggers feeding the analytics projections.
- `AiService::audit_tasks` exposes the tracker that owns streaming audit writes so the process can drain them before exit.

### Changed

- `ResilientProvider` settles the breaker through the RAII `Probe` returned by `ResilienceGuard::admit`, so a cancelled stream open no longer leaks a half-open probe slot.
- `SchemaValidator` rejects a `type` keyword it cannot interpret (an unknown type name, a non-string union member, or a non-string/non-array keyword) with `AiError::InvalidInput` instead of accepting any value.
- `AiError::HttpStatus.body` carries an `<unreadable body: …>` marker when the error response body could not be read.

- `AiProvider` implementations return `AiInferenceError` (`From<AiError>`) instead of a boxed error; tool definitions carry `ToolModelConfig` directly, so a model override is no longer round-tripped through JSON.

### Fixed

- A provider whose `api_key` secret is missing is withheld from the registry (and named in the boot error when it is the default) instead of being registered with an empty key.
- `AiRequestRepository::get_user_usage` returns zero usage for a user with no requests instead of `RowNotFound`.
- A stream dropped by its consumer before completion settles a `failed` audit row carrying the usage reported so far.
- Anthropic `generate_with_schema` fails when the response carries no `tool_use` block instead of returning an empty string.
- Image generation stores `cost_microdollars` converted from the per-image cents (×10 000), records the decoded byte size, and prices by the generated model.
- Tool-results synthesis logs the first failure before retrying instead of discarding it.

### Removed

- `AiRequestRepository::link_tool_calls_to_recent_executions`: the ai crate no longer reads the mcp-owned `mcp_tool_executions` table.

## [0.52.0] - 2026-09-14

### Breaking

- `AiRequestRepository::settle(request_id, owner, SettlementOutcome)` settles a request's terminal outcome in one transaction: the owner is checked under `FOR UPDATE`, a completion writes usage, cost, latency, the response payload, the assistant turn and the tool calls (replay-safe; a different response for an already-settled request is a `RepositoryError::SettlementConflict`), and a failure marks the row `failed` unless it is already `completed`. `update_completion`, `UpdateCompletionParams`, `AiRequestPayloadRepository::upsert_response`, `add_response_message` and `get_max_sequence` are removed.
- `AiThoughtSignatureRepository::upsert` takes a `ThoughtSignatureWrite` and `find` takes the owning `user_id`; migration `023_thought_signature_owner.sql` truncates `ai_gateway_thought_signatures` and adds `user_id` to its primary key.

### Added

- `AiRequestRepository::fail_orphaned_pending(older_than)` fails every `pending` row older than the bound with `ORPHANED_REASON` and returns the affected `OrphanedRequest { id, owner }` rows; settled rows are untouched.

### Changed

- `HeuristicScanner` scans `CanonicalRequest::safety_parts`, the provider-bound payload, rather than the canonical message list.

## [0.50.0] - 2026-09-10

### Added

- `AiRequest.upstream_latency_ms` and `UpdateCompletionParams.upstream_latency_ms`, persisted by migration `022_ai_requests_upstream_latency`. `latency_ms` measures the whole request as the caller experienced it, so gateway overhead — governance, quota, protocol translation, audit — could not be derived from it; the new column brackets the provider call alone and the difference is the overhead. The completion update writes it through `COALESCE`, so a caller that does not supply one leaves any existing value alone. It is NULL for a request that never reached a provider and for every row written before the migration, which does not backfill.

## [0.48.0] - 2026-09-08

### Added

- `AiRequestRecord` carries `client_session_id` and `request_kind`, both persisted by migration `021_ai_requests_client_session_kind` and indexed together. `RequestKind::classify` reads `max_tokens` and marks a call of one token or fewer as a `probe`, so the token-counting and cache-warming calls a client makes are no longer counted as turns; `utility` is available for a consumer that can distinguish a side call such as title generation. The migration backfills existing rows on the same rule.

### Changed

- No other functional change; the crate's `why` comments were re-cut by the comment-standards pass and the sqlx offline cache was regenerated.

## [0.47.0] - 2026-09-06

### Added

- `CanonicalUsage` and `CanonicalUsageUpdate` carry provider reasoning counts as a subset of output usage on buffered and streaming paths. Billing uses normalized input and output totals.
- Internal AI requests propagate reasoning counts through response, stream, accumulator and persistence types. `AiRequestBuilder::reasoning` sets the count separately from `tokens`; total usage remains input plus output.
- `AuditLookupResult` carries `reasoning_tokens`, and `update_error`'s `RETURNING` list includes the column.

### Changed

- **Breaking:** `CanonicalUsage` is the only usage type. `CapturedUsage`, `CostTokens` and the `TokenUsage` builder are deleted; `ModelPricing::cost_microdollars(&CanonicalUsage)` in the shared crate prices all four billable classes on both paths, so the agent path now bills cache tokens. The internal $1-per-million fabrication for an unknown provider is replaced by a warning and zero, matching the gateway. `CanonicalUsage::billable_total` is the single definition of `tokens_used`.
- `CanonicalUsageUpdate` carries the wire's own total when a frame states one, so `normalise_reasoning`'s total-based clause fires on streams; with input exclusive of cache reads the additive shape is exactly `total == billable_total + reasoning`, which also catches an additive provider that caches. The internal stream is normalised too.

### Fixed

- **Breaking (wire semantics):** `input_tokens` is exclusive of cache reads on every wire. OpenAI Chat, OpenAI Responses and Gemini report `cached_tokens` as a subset of the prompt count while Anthropic reports the two disjoint, and every adapter mapped them as disjoint — so a cached OpenAI, Gemini or Cerebras turn was charged for the cached slice at the input rate and again at the cache-read rate.
- A reply the wire cannot parse is an upstream error, not an empty turn. All four buffered parsers turned a top-level deserialisation failure into an empty canonical response that succeeded with zero usage and logged nothing; `parse_response` returns `Result<_, WireParseError>` and the fifteen internal provider call sites propagate it. Per-field `serde(default)` leniency is unchanged.
- `normalise_reasoning` enforces the reasoning invariant at runtime instead of trusting it. The OpenAI-compatible third parties (Cerebras, Moonshot, Qwen) were assumed to follow the contract because they copy the field name, and one reporting additively under-bills silently. A breakdown exceeding its parent, or a wire total overshooting input + output by exactly the reasoning count, folds the count into `output_tokens` and warns with the provider named.
- The Anthropic streaming codec carries block state, so the `with_tool_use` correction applies where a `tool_use` block was opened several frames earlier. `events_from_sse` was stateless per frame, so a client read `finish_reason: "stop"` beside a fully-formed tool call and dropped it while the audit path read `tool_use`. `AnthropicStreamState` also absorbs the message-id tracking all three callers were doing by hand.
- `mutations.rs` still writes NULL for `reasoning_tokens` on the path where the count genuinely does not exist, deliberately: the column is nullable so "not recorded" stays distinguishable from "the model did no thinking", and writing 0 would assert the second and corrupt any later aggregate.

## [0.46.0] - 2026-09-04

### Added

- `SafetyConfig` takes a `mode: enforce | warn`. Under `warn` every scanner still runs and every finding is still persisted; only the refusal is dropped, so a block list can be calibrated against real traffic instead of guesses.
- `ai_safety_findings` gains a `blocked` column, stamped by the same predicate that decides the refusal, so a report can tell "matched a block category" from "actually refused the call".
- `AiSafetyFindingRepository::list_rollup` reads those two counts back per category.
- `GatewayPolicySpec` takes a `quota_mode: enforce | warn`. Under `warn` every quota window is still reserved against and every ceiling still evaluated; a breach is recorded and the request proceeds. Without it, "warn mode" left the quota plane refusing while the other two planes only recorded.

## [0.44.0] - 2026-09-02

### Added

- Gemini thought signatures are persisted in Postgres instead of a process-local cache, so a multi-turn reasoning exchange survives the request landing on a different replica.

### Changed

- The provider registry is seeded from the services tree rather than the profile.
- `ai_requests` rows carry the `instance_id` of the replica that served them.

## [0.42.0] - 2026-08-31

### Changed

- The credit-card heuristic no longer reads trace ids, uuids and timestamps as card numbers. Luhn alone passes one in ten arbitrary digit runs, so sliding a 16-digit window over a long run all but guaranteed a hit — a 40-digit hash offered 25 attempts. A candidate must now be a *whole* digit run of a plausible card length carrying a real issuer prefix before Luhn is consulted, and a space or hyphen is absorbed only between two digits so neighbouring numbers cannot splice into one candidate.
- `"you are now"` is withdrawn from the builtin jailbreak phrase list. It matched ordinary prose and blocked real traffic.
- Excerpt padding is clamped to character boundaries. The phrase offsets come from an ASCII-lowercased copy that is byte-aligned with the source, but the ±40/80 padding was not, so a multi-byte codepoint in range panicked the scanner — a 500 on a customer request.

## [0.38.0] - 2026-08-25

### Added

- `GatewayPolicyRow` and the `policies.yaml` schema carry an integer `priority`; `AiGatewayPolicyRepository::upsert` persists it and `list_for_global` orders by `(priority ASC, name ASC)`.
- `ScannerFactory` builds a safety scanner per request from that request's `SafetyConfig`, with a blanket impl for `Fn`.

### Changed

- **Breaking:** `AiGatewayPolicyRepository::upsert` takes a `priority: i32` argument. Pass `0` to keep the previous ordering-by-name behaviour.

## [0.32.0] - 2026-08-19

### Fixed

- The base `ai_quota_buckets.sql` schema declares the post-migration shape (subject-keyed, with cost columns), so fresh installs match a migrated database instead of relying on migration 019 to rewrite the table.

## [0.31.0] - 2026-08-18

### Breaking

- **Breaking:** `HeuristicScanner` is constructed from configuration: `HeuristicScanner::new(&HeuristicConfig)` (or `Default` for the builtin phrase list) replaces the unit struct. Migrate by constructing it with the policy's `safety.heuristic` block.

### Added

- `SafetyConfig::heuristic` (`HeuristicConfig { phrases, extra_phrases, disable_builtin }`) tunes the builtin heuristic scanner's phrase list per policy; `effective_phrases` computes the resulting list, and `GatewayPolicyConfig::validate` rejects a policy that enables the scanner with an empty effective list. An extension registration named `heuristic` shadows the builtin and its config block is then ignored.

## [0.29.0] - 2026-08-05

### Added

- `ai_request_payloads.offered_tools` stores the tool definitions offered to the model; `AiRequestPayloadRepository::upsert_offered_tools` writes it and the in-process storage path populates it from `AiRequest::tools`.

### Fixed

- The in-process storage path persists the request context's actor instead of unconditionally recording a user actor, so job-attributed inference (schedulers, evaluation judges) is stored with `actor_kind = 'job'`.

## [0.28.0] - 2026-07-31

### Added

- `ai_request_payloads` carries `request_body_sha256`, `prepared_body_sha256`, and `response_body_sha256` (migration `012_payload_digests`). The digest is computed over the full bytes, so a truncated capture remains provable, and the request and prepared digests differ legitimately whenever the gateway retargets the model, clamps `max_tokens`, or strips the caller's end-user identifier.
- `HeuristicScanner` scans `CanonicalRequest.forwarded_surface` at the blocking phase, so content the canonical model cannot represent is no longer invisible to it. Each leaf is scanned as its own unit — concatenating them would let two unrelated strings splice into a match neither one contains.

### Fixed

- A streamed Anthropic completion reports its token usage. The codec turned a `message_delta` frame into either a stop event or a usage event and preferred the stop, so the one frame carrying real counts was discarded and every streamed request recorded zero tokens and zero cost. Both events are now emitted, usage first, so a consumer finalizing on the terminal event has already folded the counts in.
- `StreamStorageWrapper` replaces token counts rather than summing them. Providers report usage as a cumulative snapshot, so adding each frame double-counted any stream that reported usage more than once.
- `canonical_bridge::event_to_chunk` forwards a token count only when it is positive. `CanonicalUsage` has no presence bit, so an unreported field is indistinguishable from a reported zero, and forwarding the zeroes let a frame reporting only `output_tokens` erase an `input_tokens` an earlier frame had supplied. `tokens_used` now includes the cache counts.
- `canonical_bridge::event_to_chunk` forwards each usage count exactly as the frame reported it. It previously dropped any zero to avoid erasing an earlier count, which also discarded genuine zeroes; the presence carried by `CanonicalUsageUpdate` makes the workaround unnecessary.
## [0.27.0] - 2026-07-29

### Breaking

- **Breaking:** quota buckets are keyed by an open-vocabulary subject: `ai_quota_buckets` gains `subject_kind` (default `'user'`) and `cost_microdollars`, `user_id` becomes `subject_id`, and the unique key becomes `(subject_kind, subject_id, window_seconds, window_start)` (migration `011_subject_quota_buckets`; existing rows keep today's behaviour via the default). `IncrementParams` takes `subject_kind`/`subject_id` as plain strings — a subject may be an organization, not a user — and `QuotaBucketDelta`/`QuotaBucketState` gain `cost_microdollars`.
- **Breaking:** `QuotaWindow` gains `subject` (serde default `"user"`; any extension-registered subject-attribute dimension such as `organization`) and `max_cost_microdollars` (a spend ceiling, enforced one request late since cost is known only after the response), and is no longer `Copy`. Policy rows written before this release deserialize unchanged.

### Added

- `USER_QUOTA_SUBJECT`: the default quota-window subject slug.

## [0.25.0] - 2026-07-27

### Breaking

- **Breaking:** `AiRequestRecord::provider` and `AiRequestRecord::model` are `Option<String>`, and the matching `ai_requests` columns are nullable. A request refused before routing has no provider and no model; both columns previously held the literal `"unknown"`, indistinguishable from a provider actually named that. The `NOT NULL` pair becomes a status-keyed `CHECK` — only a `rejected` row may omit them. `AiRequestRecordBuilder::build` is infallible and returns `AiRequestRecord`; `AiRequestRecordError` is deleted. Migration `010` backfills the sentinel to `NULL` and stamps those rows `rejected`.
- **Breaking:** `RequestStatus` gains a `Rejected` variant. Migrate by covering it in any exhaustive match.

### Added

- `SafetyConfig::history` selects how far back the request-phase scanners look: `off` (the default) judges only the newest user turn, `audit` also scans earlier turns and records them at the new `request_history` phase without denying the request, and `block` restores the pre-0.25.0 behaviour. Policies written before the field existed keep working and get `off`.
- `SafetyScanner::scan_request_history` is the seam for judging turns the caller already sent. It defaults to scanning nothing and is called only when policy asks for it, so existing scanners need no change. `PHASE_REQUEST`, `PHASE_REQUEST_HISTORY` and `PHASE_RESPONSE` name the phases a `Finding` can carry.

### Fixed

- `HeuristicScanner` judges the system prompt and the newest user turn rather than the whole conversation. It read `CanonicalRequest::flatten_text`, so every turn re-scanned everything the caller had already sent: a single finding in a blocked category denied every later turn of the conversation, and a tool call the policy layer had correctly refused was replayed into the scan surface as `[tool_use:…]` for the rest of the session.
- The credit-card detector no longer splices unrelated numbers into a card. It stripped every non-digit from the flattened conversation and slid a 16-digit window over the result, so a version string, a timestamp and an identifier could concatenate into a Luhn-valid sequence while nothing present was a card number. Digits are collected per message into runs that only a space or hyphen may interrupt.

## [0.23.0] - 2026-07-24

### Added

- `ai_requests.session_id` carries a foreign key to `user_sessions` (`ON DELETE SET NULL`); the migration nulls historical orphaned rows, and the audit path creates the session row before inserting so a failed request keeps its audit trail.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.
- rmcp is upgraded to 2.x; tool content flows through `ContentBlock` in place of the removed `Content`/`RawContent` pair.

### Changed

- `ToolProvider` implementations take a typed `McpServerId` instead of a raw string, and HTTP failures preserve their underlying source instead of flattening to a string.

## [0.17.0] - 2026-06-24

### Added

- `RouteSelector` gateway extension point: the `RouteSelector` trait, `RouteSelectorEngine`, and the `register_route_selector!` / `RouteSelectorRegistration` inventory type let an extension re-route a gateway request programmatically after model-glob and `when`-predicate matching, the same way safety scanners are registered.

### Changed

- `update_completion` records cache accounting on the `ai_requests` row: `UpdateCompletionParams` gains `cache_hit`, `cache_read_tokens`, and `cache_creation_tokens`, which are persisted alongside the existing input/output/total token counts when a request completes.
- `ai_requests` gains a `route_match` column (migration `008_route_match`) recording how a request's gateway route was selected — the matched `when` predicates and/or the selector that fired — and `NULL` for a plain model-only match.

### Fixed

- Regenerated the SQLx offline query cache to match the expanded `update_completion` statement and the `route_match` column.

## [0.16.0] - 2026-06-22

### Breaking

- Error enum tuple variants that wrapped a bare message string are now struct variants with a named `message` field; match arms and constructors change from `Error::Foo(msg)` to `Error::Foo { message: msg }`.
- The minimum supported Rust version is 1.88.

### Fixed

- HTTP client-builder failures in the OpenAI image provider and tool-input serialization failures in the Anthropic provider are logged before falling back.

## [0.14.1] - 2026-06-02

### Added

- The gateway **safety-scanner extension point**. The `SafetyScanner` trait (with `Finding` / `Severity`), the built-in `HeuristicScanner` and `NullScanner`, the `SafetyScannerRegistration` inventory type, and the `register_safety_scanner!` macro now live in this crate's `services::gateway::safety` module and are re-exported at the crate root. Extensions register a scanner the same way they register gateway upstreams or marketplace filters; the consuming gateway resolves the scanner names a policy selects against the built-ins plus every registration. Scanners operate on the `systemprompt-models` canonical request/response types.

### Removed

- The unenforced `max_input_tokens_per_call` and `max_tool_depth` fields are dropped from `GatewayPolicySpec`. They were never applied; `quota_windows` and `safety` are unchanged.

## [0.14.0] - 2026-06-01

### Breaking

- `AiService::new` takes the resolved `&ProviderRegistry`: `AiService::new(&db_pool, &registry, &ai_config, tool_provider, session_provider)`. The provider and image-provider factories build clients from registry entries, and the AI config types are consumed from `systemprompt-models` rather than redeclared in this crate.

### Changed

- Provider drivers map to and from the canonical model through a new `canonical_bridge`, which owns the per-provider sampling and reasoning policy (Anthropic extended-thinking, OpenAI reasoning effort, streaming temperature defaults) and assembles the canonical request the relocated `wire::*` codecs consume. The per-provider request builders and message-model conversion modules they replaced are removed, along with the now-unused legacy Gemini provider structs.

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Removed

- `AiRequestRecord::minimal_fallback` is deleted. Construction failures propagate to the caller, which logs and skips persistence rather than writing a record with a fabricated `user_id`.

### Changed

- `ImageGenerationRequest.user_id` is now non-optional. Callers that cannot supply a `UserId` were never authorised to generate images.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Breaking
- AI gateway tenancy removed. Migration `003_drop_runtime_tenancy.sql` drops the `tenant_id` column from every `gateway_*` table. Repository signatures, request/response types, and the new `services/gateway/` module no longer carry a tenant parameter. Tenancy continues to live in the cloud deployment plane.

### Fixed
- Migration `003_drop_runtime_tenancy.sql` now guards the post-`DROP COLUMN` `ADD CONSTRAINT` statements with an `information_schema.table_constraints` check, so re-running the migration is idempotent on a database that already applied a prior revision. Operators upgrading mid-cycle should run `infra db migrate-repair --apply` to reconcile the resulting checksum drift.

### Added
- `services/gateway/` module hosting the gateway pipeline now that tenancy has been removed from request routing.

### Changed
- Gateway repositories use compile-time-verified `query!` / `query_as!` / `query_scalar!` macros instead of dynamic `query(_)` + `bind(_)`.
- OpenAI image provider and `Authorization` call sites cleaned up of `clippy::useless_borrows_in_formatting`.

## [0.10.2] - 2026-05-15

### Added
- Resilience layer around every provider call: a per-attempt timeout, retry with
  exponential backoff and jitter, a circuit breaker, and a concurrency limit,
  configured via `AiProviderConfig.resilience`.
- `AiError::HttpStatus`, `Timeout`, `CircuitOpen`, and `DependencyUnavailable`
  variants, plus `AiError::classify` distinguishing transient from permanent failures.

### Changed
- Provider HTTP clients now always apply a request and connect timeout; a hung
  connection can no longer block a request indefinitely.
- Non-success provider responses now produce `AiError::HttpStatus` carrying the
  status code and any `Retry-After` header, instead of a flattened `Internal` string.

## [0.9.2] - 2026-05-14

### Changed
- Normalized changelog formatting to match the consumer-facing house style.

## [0.3.0] - 2026-04-22

### Changed
- **Breaking:** `AiQuotaBucketRepository::increment` now takes an `IncrementParams` struct grouping `tenant_id`, `user_id`, `window_seconds`, `window_start`, and `delta`. Migrate by constructing `IncrementParams` at the call site.
- **Breaking:** `AiRequestPayloadRepository::upsert_request` and `upsert_response` now take an `UpsertPayloadParams` struct grouping `body`, `excerpt`, `truncated`, and `bytes`. Migrate by constructing `UpsertPayloadParams` at the call site.

### Added
- Re-exported `IncrementParams` and `UpsertPayloadParams` from the crate root.

## [0.1.3] - 2026-03-20

### Added
- Typed `OpenAiStreamChunk`, `OpenAiStreamChoice`, and `OpenAiStreamDelta` structs for OpenAI streaming.
- Pricing-based cost calculation in `StreamStorageWrapper` driven by `ModelPricing`.
- Token usage accumulation during streaming covering input, output, total, cache read, and cache creation tokens.

### Changed
- **Breaking:** Provider streaming implementations now return `StreamChunk` instead of raw strings. Migrate by matching on `StreamChunk` variants in stream consumers.
- `StreamStorageWrapper` captures token usage and finish reason from `StreamChunk::Usage` during streaming.
- `capture_usage` now accepts a `StreamChunk` directly instead of individual parameters.
- OpenAI streaming parser uses typed `OpenAiStreamChunk` in place of `serde_json::Value`.

## [0.1.2] - 2026-02-03

### Added
- `StreamStorageWrapper` for capturing and storing streaming AI response data.
- Request storage tracking on `generate_stream` and `generate_with_tools_stream`.

### Changed
- **Breaking:** Cost tracking field renamed from `cost_cents` (INTEGER) to `cost_microdollars` (BIGINT) for sub-cent precision. Migrate by reading the new column and dividing by 1_000_000 to recover dollars.
- `RequestStorage` now implements `Clone` to support stream-wrapper ownership.
- Regenerated SQLx offline query cache.

## [0.1.0] - 2026-02-02

### Added
- Anthropic web search support via the `web_search_20250305` tool.
- OpenAI web search support.

### Changed
- Updated AI provider model identifiers to the latest published versions.

### Fixed
- Model configs are now selected correctly for image providers and search-capable models.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.12] - 2026-01-26

### Fixed
- Gemini Google Search grounding no longer fails with "Function calling config is set without function_declarations"; `tool_config` is omitted from search requests.

## [0.0.11] - 2026-01-26

### Fixed
- Gemini Google Search grounding is now forced via `tool_config` `mode: Any` instead of relying on `AUTO`.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure.

### Fixed
- Schema validation now accepts VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Each domain crate now owns its SQL schemas via the `Extension` trait under the distributed schema-registration pattern.

### Removed
- Centralized module loaders from `systemprompt-loader`.

### Fixed
- `include_str!` paths no longer point outside the crate directory, allowing standalone compilation from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
