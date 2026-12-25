# Changelog

## [0.91.0] - 2026-12-25

### Breaking

- `SubjectAttributeSource::known_values` returns `Option<Vec<SubjectValue>>`. Migrate by returning `SubjectValue::new(value, display_name)`, or `SubjectValue::plain(value)`.

### Added

- `authz::SubjectValue`, a subject value with its display name.

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.90.0] - 2026-12-17

### Breaking

- `subprocess::inherited_parent_env` takes the names of the variables the profile interpolates and forwards each one the parent has set. Migrate by passing `Profile::referenced_variables(path)?`, or `&[]`.

## [0.89.0] - 2026-12-16

### Breaking

- `SignedManifestEnvelope` gains `signatures: Vec<EnvelopeSignature>`, with new `EnvelopeSignature` and `ManifestSigAlg`; `subprocess::environ_identifies_api_server` takes the installation root and `API_SERVER_SERVICE` is removed; `TokenError::UnsupportedAlgorithm` gains `expected`. Migrate a struct literal by adding the fields.

### Added

- `bridge::manifest::key_id_for_pubkey`.

## [0.88.0] - 2026-11-30

### Breaking

- `McpHopIdentity` gains `credential_exp`. Migrate a struct literal by adding `credential_exp: None`; a hop token without the claim decodes it as `None`.

### Added

- `mcp::events`: `ToolsetEventType`, `ToolsetEvent`, `EventSubscription` and `EventAudience`.

## [0.87.0] - 2026-11-24

### Added

- `text::without_nul` and `text::json_without_nul` replace each NUL with U+FFFD, borrowing a value that has none.

## [0.86.0] - 2026-11-23

### Breaking

- `bridge::gateway::DevicePatResponse` gains `ui_code: Option<String>`. Migrate a struct literal by setting `ui_code: None`.
- `bridge::gateway::WhoamiResponse` gains `attributes: BTreeMap<String, Vec<String>>`. Migrate a struct literal by adding `attributes: BTreeMap::new()` or `..WhoamiResponse::default()`.
- `bridge::manifest::ManagedMcpServer` gains `toolsets: Vec<String>`. Migrate a struct literal by setting `toolsets: Vec::new()`.
- `documents::GrantEventKind` gains `PublicLinkCreated`, `PublicLinkOpened`, `PublicLinkRevoked`, `InviteCreated`, `InviteClaimed` and `InviteRevoked`. Migrate an exhaustive `match` by adding the six arms.
- `notifications::NotificationEvent` gains `actor_is_system: bool` (`#[serde(default)]`, so events already in the outbox decode as `false`). Migrate a struct literal by setting `actor_is_system: false`; `NotificationEvent::new` already does.

### Added

- `path_confine::logs`: the disk log-file helpers, confined beneath a logs root, with `LogFileError`.
- `authz::SubjectAttributes::iter`; `SubjectSourceHandle` and `AlreadyBound` live in `authz::handle` and stay re-exported from `authz`.
- `paths::PUBLIC_DOCUMENT_LINKS` (`/s`).
- `NotificationEvent::with_actor_is_system(bool)`: marks an event the platform produced on its own schedule, whose `actor` is the account it is attributed to rather than a person who acted.

## [0.85.0] - 2026-11-21

### Breaking

- `auth::TokenError` gains `SignInTimeMissing`: a `UserJwtRequest` with `browser_session` or `ui_session` set states its `auth_time`. Migrate by setting it to when the person signed in.
- `auth::ui_session` is removed with `UI_SESSION_ACCESS_TTL_SECS`, `UI_SESSION_ABSOLUTE_SECS`, `UI_SESSION_STEP_UP_MAX_AGE_SECS` and `step_up_required`. Migrate by reading the lifetimes from `systemprompt_manifest::profile::UiSessionConfig` (`Config::ui_session`) and calling its `step_up_required`.

## [0.84.0] - 2026-11-20

### Breaking

- `Pathway::CommentReopened` sits between `CommentResolved` and `Entered`, so `Pathway`'s derived `Ord` changes; pathways are stored and serialised by name, so no stored row changes.
- `DocumentEventName` gains `DriveChanged` and `CommentReopened`, and `DocumentEventName::ALL` holds 21 names. Migrate an exhaustive match by adding the arms.
- `brain::Pathway` gains `CommentReopened` (`comment_reopened`). Migrate an exhaustive match by adding the arm.
- `DocumentEventName` gains `DriveChanged`, and `DocumentEventName::ALL` holds 20 names. Migrate an exhaustive match by adding the arm.
- `JwtAudience` gains `Ui`, `CustomClaims` gains `ui_session`, `UserJwtRequest` gains `ui_session` and `auth_time`, `AuthContext` gains `ui_session_auth_time`, and `TokenError` gains `UiSessionShape`. Migrate a struct literal with `ui_session: false`, `auth_time: None`, `ui_session_auth_time: None`, and add the match arms.
- `brain::CommentAnchorRef` gains `cells: Option<CellRange>` (`#[serde(default)]`, skipped when `None`, so stored payloads still decode). Migrate a struct literal by setting `cells: None`.

### Added

- `documents::CellRange` (with `CellRangeError`, `MAX_CELL_COLUMN`, `MAX_CELL_ROW`): a validated A1 range, `B2` or `B2:D9`, columns to `XFD` and rows to 1 048 576, start top-left; parsed once, serialised as its upper-case text, and the anchor of a comment on a spreadsheet cell range.
- `DocumentDriveChangedEvent` (`document.drive.changed`, `{ "v": 1 }`): the id-less per-user hint that something the recipient can read changed.
- `DocumentCommentReopenedEvent` (`document.comment.reopened`), `BrainEventKind::COMMENT_REOPENED` / `comment_reopened()` and the `CommentReopened` brain payload.
- `auth::ui_session`: the UI-session lifetimes (`UI_SESSION_ACCESS_TTL_SECS`, `UI_SESSION_ABSOLUTE_SECS`, `UI_SESSION_STEP_UP_MAX_AGE_SECS`) and `step_up_required`; `JwtAudience::FIRST_PARTY_AND_UI`; `JwtClaims::ui_session_well_formed`; `RequestContext::{with_ui_session, is_ui_session, ui_session_auth_time}`.

## [0.83.0] - 2026-11-17

### Breaking

- `AiRequest` gains the `reasoning` field. Migrate a struct literal by setting `reasoning: None`, or build through `AiRequestBuilder`.
- `AiContentPart` gains `ToolUse`, `ToolResult` and `Thinking`. Migrate an exhaustive match by adding the arms.

### Added

- `ReasoningParams` and `ReasoningEffort`, set with `AiRequestBuilder::with_reasoning`: `thinking_budget_tokens` is the thinking budget of the Anthropic and Gemini wires, `effort` the reasoning effort of the OpenAI wires.
- `AiContentPart::tool_use`, `tool_result` and `thinking` constructors for replaying a tool turn.

## [0.82.0] - 2026-11-16

### Added

- `BuildIdentity`: the product name, version and optional source revision of the binary that embeds core.

## [0.81.0] - 2026-11-12

### Breaking

- `OAuthRequirement` gains `service_only`, and `Permission::implies` is replaced by `grants`, which grants by tier. Migrate by setting `service_only: true` on service-only servers and calling `grants`.
- `validate_outbound_url` and `validate_outbound_url_with_trust` take a `LoopbackPolicy`, and `OutboundUrlError` gains `Loopback`, `BlockedAddress`, `Unresolved` and `ProxyHost`. Migrate by passing the policy and adding the match arms.
- `TokenError` gains `ClaimsExpiry`, and `bridge::manifest::MANIFEST_SCHEMA_HEADER` is replaced by `headers::BRIDGE_MANIFEST_SCHEMA`. Migrate by adding the match arm and importing the header from `systemprompt_identifiers`.

### Added

- `subprocess::SecretGrant` and `VERIFICATION_KEYS_ENV`: MCP servers and agents declare the secrets their child process receives.

## [0.79.0] - 2026-11-05

### Breaking

- **Breaking:** `RetrievalDoc`, `RecallQuery`, `KindDecl` and `FieldDecl` gain fields. Migrate struct literals by adding them, or build a `RecallQuery` with `RecallQuery::new`.
- **Breaking:** `WithheldReason` gains `UnknownName` and `NoSignal`, and `WithheldReason::Unavailable` changes discriminant from 11 to 13. `BrainDeclError` gains `DisplayNotTextField`, `LimitOverMax`, `StopWordNotToken` and `AskNotToken`. Migrate exhaustive matches by adding the arms.

### Added

- `DriveTrashRequest`, `DriveTrashResponse` and `DriveMoveRequest`, and `ApiPaths::{BRIDGE_DRIVE_TRASH, BRIDGE_DRIVE_MOVE}`.
- `brain::{RecallRerank, RerankedFact}`, `KindDecl::{ask_words, asked_by}`, `MAX_LINKS_DEPTH` and `MAX_SUBJECT_LIMIT`.

## [0.78.0] - 2026-11-04

### Breaking

- **Breaking:** `brain::SubjectKeyError` is an enum (`Shape`, `KindLength { len }`, `IdLength { len }`) instead of a tuple struct; `SubjectKey::try_new` and `FromStr` bound the kind to 1..=64 and the id to 1..=255 characters.
- **Breaking:** brain structs gain fields, so a struct literal or exhaustive destructure no longer compiles: `StoredBlock.late`; `RecallCtx.{as_of, held_keys}`; `BrainFact.{observed_at, usage_cited_rate, usage_ignored_rate}`; `FieldDecl.alias`; `EnteredFact.observed_at`; `TierWeights.linked`; `RecallQuery.{links_weight, synonyms, search_max_df, search_quorum, search_retry_quorum, search_quorum_over, alias_min_sim, max_subjects}` (build it with `RecallQuery::new`); `RetrievalDoc.{links_weight, search_max_df, search_quorum, search_retry_quorum, search_quorum_over, alias_min_sim, max_subjects, fill_order, linked_share, min_fused_score, context_share, usage_weight, usage_min_recalls, extension_max_candidates}`, every one defaulting to the 0.77 behaviour except `fill_order: rank`.
- **Breaking:** exhaustive enums gain variants: `Pathway::Session`, `BrainDeclError::{ZeroLimit, NegativeScore}`, `RetrievalTier::Linked` and `WithheldReason::{Disputed, MaxFacts, LowScore, ContextCap}`. `RetrievalTier` and `WithheldReason` variants are inserted in the middle, so discriminants and `PartialOrd` order shift for `Context`, `FullText`, `Extension` and `Quota`, `Budget`, `Unavailable`.
- **Breaking:** `RecallQuery` no longer derives `Eq`.

### Added

- `ai::EmbeddingRequest`, `EmbeddingResponse` and `EmbeddingUsage`, with typed `ModelId` and `ProviderId` identifiers; `EmbeddingUsage::estimated` marks usage estimated from the text.
- `brain::SynonymsDoc` and `SynonymsError`, the `synonyms` config document; `FillOrder` and `QuorumUnit` for `RetrievalDoc`.
- `SessionTurnClosed` and `BrainEventKind::session_turn_closed` (`session.turn.closed`), and `BRAIN_CONSOLIDATE_PURPOSE`.
- `MAX_SUBJECT_KIND_LEN` and `MAX_SUBJECT_ID_LEN`.
- `RecallCtx::with_as_of`, which caps the instant at `now`, `RecallCtx::with_held_keys` and `RecallQuery::new`.

### Changed

- `validate` checks the `retrieval.yaml` values: weights and shares must be finite and non-negative, a negative or non-finite `min_fused_score` is `NegativeScore`, and a zero `max_facts`, `max_subjects` or `extension_max_candidates` is `ZeroLimit`.

## [0.77.0] - 2026-11-01

### Breaking

- **Breaking:** `Notification` replaces `excerpt` and `actor_display` with `title` and `body`, and `NotificationEvent` replaces `excerpt`/`with_excerpt` with `title`, `body`, `with_title` and `with_body`; `with_via_agent` takes an `AgentName`. Migrate feed clients by rendering `title` and `body` and resolving the actor from `actor_user_id`, and producers by setting a title or body on the event.

### Added

- The `brain` module: facts, revisions, scopes, sources, subjects, statements, statuses, candidates, extraction requests, recall plans, outcomes, proposals, the `services/brain/` declaration types with their validation, and the pipeline version.
- `RequestActor`, `bearer_actor` and `agent_name`, the actor a bearer credential acts as, and `MemoryPreference`, read from the `x-systemprompt-memory` header.

## [0.76.0] - 2026-10-29

### Breaking

- **Breaking:** `DocumentLiveReadyEvent` gains `seq`, the last update the session had logged when the channel subscribed, and `LiveResyncReason` gains `RelayLost`. Migrate struct literals by adding the field and exhaustive matches by adding the variant.
- **Breaking:** `SignedManifest` gains `allow_user_disable: bool`, `branding: Option<InstanceBranding>` and `bridge_versions: Option<BridgeVersionWindow>`. Older bridges ignore the keys. Migrate struct literals by adding `allow_user_disable: false, branding: None, bridge_versions: None`.
- **Breaking:** `ErrorCode` gains `Gone`, declared before `ServiceUnavailable`, so the implicit discriminant of `ErrorCode::ServiceUnavailable` moves from 10 to 11. Migrate by adding an arm (or a wildcard) to exhaustive matches, and by not persisting or comparing `ErrorCode` as an integer.

### Added

- Notification models (`notifications` module) and issue report models (`issues` module).
- `bridge::instance`: the discovery document, `InstanceBranding` and `BridgeVersionWindow`.
- `ErrorCode::Gone` and `ApiError::gone`.

### Fixed

- Skill frontmatter pass-through keys render sorted at every depth, so the bridge reproduces the signed skill digest.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `DocumentSharedEvent` gains `v`, `via_agent`, `comment_id` and `created_at`, and `DocumentEventName` gains `CollabDegraded` (`DocumentEventName::ALL` holds 19). Migrate struct literals and exhaustive matches.
- **Breaking:** `subprocess::deployment_host` and `is_deployment_host` take the marker variables to consult; `ANY_DEPLOYMENT_HOST_MARKERS` is the profile-independent set.
- **Breaking:** `DocumentSharedEvent` gains `document_name`, `recipient_user_id`, `shared_by` and `message`; `DocumentEventName` gains `Awareness`, `AccessRequested`, `CommentUpdated`, `CommentDeleted` and `CommentMentioned`.
- **Breaking:** `TokenInteraction` gains `Interactive`, and `BridgeAccessRequest` gains `interactive`.

### Added

- `AwarenessState`, `AwarenessMode`, `AwarenessCursor`, `AwarenessViewport`, `DocumentAwarenessEvent`, `DocumentLiveReadyEvent`, `DocumentLiveResyncEvent` with `LiveResyncReason`, and `DocumentLiveClosedEvent`.
- The bridge `device_token` and the Drive `proposed` commit status.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `ManifestOpenCode::theme` becomes `themes` plus `default_theme` and `theme_mode` (`ThemeMode`); the wire's single `theme:` form is still read.
- **Breaking:** `ErrorCode` gains `PayloadTooLarge` (413) and `Locked` (423), built with `ApiError::payload_too_large` and `ApiError::locked`.
- **Breaking:** `bridge::opencode::Lockdown` gains `allowed_plugins`, and `bridge::opencode::ModelEntry` gains `name: Option<String>`. Migrate struct literals by passing `allowed_plugins: &[]` and `name: None`.

### Added

- The `documents` module: access levels and actions, the bridge Drive sync protocol, document event payloads (including comment, share, ownership, collab and proposal events) and the `document://` URI; `ApiPaths` gains the documents, document-folders and bridge Drive paths.
- `bridge::opencode::agents_md`, the `AGENTS.md` renderer shared by the bridge and `core services validate`.

## [0.73.0] - 2026-10-25

### Breaking

- `providers::ApiSurface` is replaced by `ClientFamily` (`claude`, `openai`, `gemini`); "not advertised" is an empty `clients` list, not a `backend` variant.
- `ProviderHealth` replaces `surface` with `clients: Vec<ClientFamily>` and gains `credential`; `ProviderCredentialStatus.provider` is `credential`.

### Added

- `providers::{CONTEXT_VARIANT_SUFFIX, LONG_CONTEXT_WINDOW, has_context_variant, with_context_variant}`.

## [0.71.0] - 2026-10-21

### Added

- `ProviderCredentialStatus` and `SetProviderCredentialRequest` for `/v1/me/provider-credentials`.

### Changed

- **Breaking:** `ProviderHealth` gains `display_name` and `personal_key`.

## [0.70.0] - 2026-10-18

### Added

- `ConfigPlaneError` API mapping, answering `409` for a console write to a `file`-authoritative plane.

## [0.69.0] - 2026-10-15

### Added

- Manifest schema 2: `SkillEntry.source` (`SkillSource`), `MANIFEST_SCHEMA_VERSION = 2`, `MANIFEST_INLINE_SCHEMA_VERSION = 1` and `MANIFEST_SCHEMA_HEADER`.

### Breaking

- `SkillEntry.instructions` is `Option<String>`.

## [0.66.0] - 2026-10-13

### Added

- `auth::AccountKind` and service-account fields on `User`, `AuthenticatedUser` and `AuthUser`.
- A2A 1.0.1 wire models: `a2a::{Part, PartContent, StreamResponse, SendMessageResult, PROTOCOL_VERSION, VERSION_HEADER}`, security schemes, artifact extensions and message metadata.
- `headers::CALLER_PURPOSE` and `headers::MCP_SERVER`; `RequestContext::with_caller_purpose` / `caller_purpose()`.

### Breaking

- The A2A models follow the 1.0.1 wire: one `Part` object, `SendMessageResult`, `StreamResponse` frames, and `TaskState` without `PENDING`/`UNKNOWN`.
- `ConnectorConfig`, `ExecutionContext`, `AuthenticatedUser`, `AuthUser`, `UserApiKey`, `IssueApiKeyParams`, `CreateApiKeyParams` and `BridgeAccessRequest` gain fields; struct literals must name them.

## [0.63.1] - 2026-10-08

### Fixed

- `subprocess::inherited_parent_env` forwards `FLY_MACHINE_ID`, so MCP and agent subprocesses resolve the same replica identity as the gateway.

## [0.63.0] - 2026-10-07

### Breaking

- The provider wire codecs move to the new `systemprompt-wire` crate: `systemprompt_models::wire::*` is `systemprompt_wire::*`, `schema::*` is `systemprompt_wire::schema::*`, `services::{WireProtocol, Hosting, ModelLimits}` are `systemprompt_wire::{WireProtocol, Hosting, ModelLimits}` and `services::providers::{is_vertex_host, names_a_project_literally, PROJECT_PLACEHOLDER, REGION_PLACEHOLDER}` are `systemprompt_wire::hosting::*`. Migrate by depending on `systemprompt-wire` and renaming the paths.
- `wire::origin` is `systemprompt_models::origin`, `wire::BUFFERED_BODY_LIMIT_BYTES` is `net::BUFFERED_BODY_LIMIT_BYTES`, `gateway_hash` is `systemprompt_identifiers::gateway_hash`, and `services::ApiSurface` and `services::providers::without_context_variant` are `providers::{ApiSurface, without_context_variant}`.
- The services manifest and boot-time configuration move to the new `systemprompt-manifest` crate: `systemprompt_models::{services, validators, profile, config, paths, env, secrets}` are `systemprompt_manifest::{…}` with the same root re-exports; `bridge::profile::{build, BridgeProfileParams, provider_health, is_model_servable}` are `systemprompt_manifest::bridge_profile::*` (the response types stay in `bridge::profile`) and `mcp::McpDeploymentProvider` is `systemprompt_manifest::services::McpDeploymentProvider`. Migrate by depending on `systemprompt-manifest` and renaming the paths.
- Manifest types the signed bridge manifest carries stay here under new paths: `services::{HookEvent, HookCategory}` are `hooks::*`; `services::{ComponentSource, ComponentFilter, PluginComponentRef, PluginHooksRef, PluginDependency}` (and the root re-exports) are `plugin::*`; `services::AutoUpdatePolicy` is `bridge::update_policy::AutoUpdatePolicy`; `services::ExternalPluginSkills` is `bridge::manifest::ExternalPluginSkills`.
- Renames: `errors::ConfigError` is `GlobalConfigError`, `errors::ConfigValidationError` is `ServicesValidationError` (without the unused `MissingSystemAdmin`), `auth::AuthError` (and the root `AuthError`) is `AuthRequestError`, and the plan-step `ai::ToolCallResult` is `PlannedToolResult`.
- `ApiError` is the single HTTP error model: it keeps the internal cause as a logged, never-serialised source and redacts every 5xx body to the code's fixed message; `ApiError::from_extension` renders an `ExtensionError` and `From<RepositoryError>` maps not-found to 404 and conflicts and constraint violations to 409. `InternalApiError`, `ServiceError` and `ErrorResponse` are removed. Migrate by returning `ApiError`.
- `FromStr` for `RuntimeStatus`, `StepStatus`, `StepType`, `TaskState`, `ApiKeyLocation`, `MetricStatus`, `Environment`, `LogLevel` and `OutputFormat` returns `errors::ParseEnumError { kind, value }` instead of `String`; secrets loading fails with the typed `errors::SecretsError` (`Parse`, `PepperTooShort { min, actual }`).
- Identity types: `RequestContext` takes its actor as an argument and holds `Option<JwtToken>`/`Option<AccessTokenId>` instead of empty sentinels, and `RequestMetadata`, `ExecutionMetadata` and `AiResponse` lose their sentinel `Default`s; `AuthenticatedUser.id` is a `UserId`; artifact provenance carries `McpExecutionId`, `SkillName` and `McpToolName` and `ExecutionMetadata::to_object` returns `Result<Map, serde_json::Error>`; `AgUiEventBuilder` text-message and tool-call constructors take `MessageId`/`AiToolCallId`; `CloudTenantInfo.app_id` is `Option<CloudAppId>`; `bridge::HostKind` replaces `bridge::profile::KNOWN_HOSTS` and the `bridge::ids` duplicates (`PluginId`, `SkillId`, `RuleId`, `SkillName`, `RuleName`, `ToolName`, `ManagedMcpServerName`) are removed in favour of `systemprompt_identifiers`. Migrate by passing typed ids.
- `McpRegistry` is a native async trait and `DynMcpRegistry` is removed.
- `FrameOptions` is defined in `systemprompt_provider_contracts` (still re-exported as `profile::FrameOptions`), and the crate no longer depends on `systemprompt-extension`.
- The bridge gateway bodies `WhoamiResponse`, `SelfEnrollRequest`, `SelfEnrollResponse`, `DevicePatResponse` and `ReleaseManifest` are defined once in `bridge::gateway` (moved from `systemprompt_api::routes::gateway`); `WhoamiResponse.user_id` and `email` are `Option` and omitted when unset, and a decoded `ReleaseManifest` requires `size`.
- The bridge manifest `HookEntry` gains `timeout: Option<u32>`, `SkillEntry` gains `frontmatter`, and `ManifestMarketplace` gains `external_plugins: Vec<ManifestExternalPlugin>` and `claude_code: Option<ManifestClaudeCode>`; `ManifestMarketplace.external_marketplaces` is `Vec<ManifestExternalMarketplace>`, a tolerant mirror built with `From<ExternalMarketplace>`. A struct literal must name the new fields (`None` / `vec![]` keep the old behaviour). `bridge::manifest::skill_frontmatter` holds `PLATFORM_OWNED_SKILL_KEYS`, `is_platform_owned_skill_key` and `render_passthrough_frontmatter` (moved from the manifest crate).
- `BaseRoles` is the role-name constants only; the `BaseRole` struct, `available_roles` and `is_admin_permission_wildcard` are removed.
- The `api::cloud` short-name aliases (`ApiError`, `ApiResponse`, `Tenant`, `TenantInfo`, …) and `TransportProtocol` are removed. Migrate by using the canonical `Cloud*` names and `ProtocolBinding`.

### Added

- `attribution::{RequestAttribution, AttributionEntry, AttributionSource, ScopeBinding}` for gateway scope attribution.
- The validated Claude Desktop fleet policy and native-tool types the signed manifest carries; deferred-tool defaults are gated on signed fleet compatibility.

### Removed

- `mcp::McpToolProvider` and `DynMcpToolProvider` (no implementation). Migrate by implementing `systemprompt_traits::ToolProvider`.
- Dead and vestigial code: the `repository` module (`WhereClause`, `ServiceRecord`, `filter_running_services`), the unused `ToolExecution` and `RowParseError`, the `admin` DTO module, the `StepDetail` alias and 182 unused root re-exports.

### Fixed

- `Permission` serialises `HookGovern`/`HookTrack` as `hook:govern`/`hook:track`, so `scopes: [hook:govern]` parses and a serialised `AuthenticatedUser` round-trips.

## [0.61.0] - 2026-09-23

### Added

- `ProviderEntry::accepted_betas` (`Option<BTreeSet<AnthropicBeta>>`): the `anthropic-beta` flags a provider forwards from a client request; unset, first-party hosting forwards every flag and Vertex AI forwards none.
- `wire::anthropic::{AnthropicBeta, BetaHeader, BetaPolicy}` and `UpstreamDialect::beta_policy`: a forwarded `anthropic-beta` header is parsed into typed flags, narrowed by the policy the (wire, hosting) pair resolves, and rendered back or omitted.
- `ProviderRegistryError::ReservedExtraHeader`: a provider whose `extra_headers` names `authorization`, `x-api-key`, `x-goog-api-key`, `anthropic-version`, `content-type`, `content-length` or `host` is refused at registry validation, since the upstream seam sends those itself and the request builder appends rather than replaces.

## [0.60.0] - 2026-09-23

### Breaking

- **Breaking:** `feedback::analytics` (the normalized fact and change contracts of the retired feedback engine) is removed.
- **Breaking:** `feedback::verification` (`DependencyVerificationInput`, `DependencyVerificationRequest`, `DependencyVerificationManifest`, `VerifiedRevisionManifest`) and `FeedbackContractError::DependencyCycle` are removed with Git dependency verification.
- `wire::anthropic::auth_headers` is removed; headers for a (wire, hosting) pair come from `wire::upstream::UpstreamDialect`.

### Added

- `services::providers::Hosting` (`FirstParty`, `Vertex`) and `is_vertex_host`: hosting is read from the endpoint host, the one place that decision is made; the registry validator, Vertex discovery and the Gemini adapter use it.
- `wire::upstream::UpstreamDialect` and `VERTEX_ANTHROPIC_VERSION`: URL path, API-key header, required headers and body envelope per (wire, hosting). Claude on Vertex posts to `/models/{model}:rawPredict` / `:streamRawPredict`, carries `anthropic_version: vertex-2023-10-16` in the body, and drops `model` and a forwarded `anthropic-version` header.
- `ProviderEntry::find_served_model` (catalog id, else the upstream name) and `ProviderEntry::hosting`; `providers::upstream_model_in`.
- `wire::anthropic::{SseFrameDecoder, sse_to_canonical_events}`: Anthropic SSE framing shared by the gateway and the AI service.

### Changed

- Gateway validation prices and checks the governance of a route's fallback against models reached by catalog id or by upstream name, matching what a failover serves.

### Fixed

- The Vertex rate card records Google's 2026-10-21 retirement of `qwen.qwen3-coder-480b` and `zai.glm-5` (models/deprecations/open-models); discovery withholds them from 2026-09-21 and hides a declaration of either after the date.
- `ProviderEntry::effective_governance` resolves the served model by catalog id or upstream name, so a model-level governance override applies when the model is reached by its upstream name (a failover, or a route `upstream_model`). It fell back to the provider default, which could pass a route requirement the served model does not meet.

## [0.59.0] - 2026-09-22

### Breaking

- **Profile:** the `evaluation:` block is `judge:` (`JudgeProfile { automatic }`) — what it has configured since the evaluation engine was removed. `Profile.evaluation` is `Profile.judge` and `PluginHooksRef.evaluation` is `PluginHooksRef.judge`; Rust field accesses must be renamed. Both structs deny unknown fields, so both keep `alias = "evaluation"` and a deployed `profile.yaml` or a plugin kit still on the old key continues to load. The aliases go once every pinned kit has been republished.
- **Rate limiting:** `config::RateLimitConfig` is deleted and `Config.rate_limits` holds `profile::RateLimitsConfig`, as its `retention`, `content_negotiation` and `security_headers` neighbours already held their profile types; `production()`, `testing()` and `disabled()` move onto `RateLimitsConfig`. No value changes — the twin's literals and the wire type's `const fn` defaults agreed pairwise.
- **Wire origin:** `NativeMarker` is re-cut around what Claude Code sends: `ClaudeDesktopEntrypoint`, `ClaudeCliEntrypoint`, `ClaudeMetadataUserId`, `ClaudeMetadataJson`, `CodexTurnMetadata`. `OpencodeSessionJson` is gone; it never matched OpenCode traffic. `ClientKind::same_runtime` is new.

### Added

- **Profile:** a `retention:` block carries every deletion window in one place — `logs` 30 d, `analytics_events` 90 d, stored AI request messages following `ai.history.retention_days`, `mcp_tool_executions` 365 d, processed outbox rows 7 d, raw payload bodies 7 d, `governance_decisions` 180 d. Retention was previously an operator's memory.
- **Rate limiting:** `RateLimitsConfig::per_second_budgets` is the list both validators iterate, so a new budget is validated by existing code. The two validators had drifted — the profile-side one checked `gateway_per_second` but neither registry budget, the runtime-side one checked both registries but not the gateway, and neither checked `bridge_auth_per_second` — so a zero in the wrong field passed whichever validator did not name it. `bridge_auth_per_second` (default 20) is new.
- `without_context_variant` strips Claude Code's `[1m]` context marker so `claude-sonnet-5[1m]` resolves to the base catalog entry; `ProviderModel::matches`, `effective_upstream_model` and `GatewayRoute::matches` all read through it.
- `BridgeProfileResponse.model_limits` advertises each visible model's context window and max output tokens, with `AdvertisedLimits`. Absent from an older server, so it defaults to empty.

### Changed

- **Rate limiting:** every `rate_limits.*_per_second` field documents the route group it governs. All thirteen stay: each is wired to a distinct mount site, so collapsing them would remove real operator control, and nobody could previously tell what `contexts_per_second` covered without reading the router.
- **MCP:** `ToolExecutionResult.completed_at` is `Option`. A hook-only row — an in-process call no server observed — stores no completion time rather than the ~0 ms its own timestamps implied, so averages and percentiles ignore it by construction.
- The default Anthropic catalog adds Opus 5.5 and drops the retired Opus 4.6, 4.7, 4.8 and Sonnet 4.6 entries; pricing reconciled 2026-09-22.

### Fixed

- **Feedback:** a receipt whose file is not meant to be executable verifies on a host with no POSIX mode bits. The bridge reported every file's mode check as unavailable on Windows, so no receipt from such a host was ever fully verified: the installation counted for nothing in adoption and every invocation on it was attributed as `revision_unknown`. The content digest is the whole check for a plain file.

## [0.58.0] - 2026-09-21

### Breaking

- **Gateway/model contracts:** `CanonicalRequest` gains top-level `cache_control`, `ModelCapabilities` gains `prompt_caching`, and `GatewayConfigSpec` / `GatewayConfig` gain `automatic_prompt_caching`. Existing YAML defaults automatic caching on and model capability off; Rust struct literals must supply the new fields.
- **Provider catalog:** `ProviderModel` gains `hidden`. Existing YAML defaults it to `false`; Rust struct literals must supply the field.

### Added

- The default Anthropic catalog declares prompt-caching support for every active Claude model. The canonical Anthropic codec preserves top-level automatic-cache directives as well as explicit block breakpoints.

### Fixed

- Model discovery and Bridge profiles advertise canonical IDs only. Aliases remain accepted for routing without producing duplicate picker entries.
- The default Anthropic catalog advertises the current Fable 5.1, Opus 5, Sonnet 5 and Haiku 4.5 lineup and hides active legacy generations. Retired Opus 4.1, Opus 4 and Sonnet 4 entries are removed; configured routes must migrate to Opus 4.8 or Sonnet 4.6.

## [0.57.0] - 2026-09-19

### Breaking

- **Models:** `mcp::deployment::ToolMetadata` gains `arguments: serde_json::Map<String, serde_json::Value>`. Existing configuration defaults to an empty map; Rust struct literals must supply `arguments` or use `..Default::default()`.

## [0.56.0] - 2026-09-18

### Breaking

- **Breaking:** `services::gateway::GatewayRoute` gains `name: Option<String>` and `description: Option<String>`; `services::providers::ProviderEntry` gains `display_name: Option<String>` and `description: Option<String>` (all `#[serde(default, skip_serializing_if = "Option::is_none")]`, so existing YAML parses unchanged and absent values are not written); struct literals must name them. `GatewayConfig`'s default route sets both to `None`.

## [0.55.1] - 2026-09-18

### Added

- `feedback::InvocationSkillIdentity.marketplace_hash: Option<String>` (`#[serde(default)]`), the marketplace version hash the plugin was served from.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** `Profile` gains `observability: ObservabilityConfig` (`#[serde(default)]`); struct literals must name it.
- **Breaking:** `services::gateway::GatewayRoute` gains `fallback_provider: Option<ProviderId>` and `fallback_upstream_model: Option<String>` (`#[serde(default)]`); struct literals must name them.
- **Breaking:** `profile::GovernanceConfig` gains `audit: AuditConfig` (`#[serde(default)]`); struct literals must name it.
- **Breaking:** `PluginHooksRef` gains `evaluation: bool` (`#[serde(default)]`); struct literals must name it. Validation requires one owner for `hooks.evaluation`, and that owner must also own the governance hooks.
- **Breaking:** `mcp::Deployment.binary` / `.port` are `Option`; an `external` server declares none of `binary` / `package` / `port`, an internal one must declare `binary` and `port`.
- **Breaking:** `wire::gemini::request_parts` is a module (`content_to_part`, `plain_text_part` moved out of `request.rs`); `wire::gemini::streaming_parts` holds the text/thought/function-call emitters. `services::gateway::{slugify_pattern, synthesize_route_id}` live in `route_id.rs` (re-exported unchanged). `CanonicalContent::text` / `SystemBlock::text` take `impl Into<String>`.

### Added

- `ProviderEntry::upstream_model_for` maps a route override through the catalog (id or alias → the entry's wire `upstream_model`); an unlisted override still passes through verbatim.
- `profile::{ObservabilityConfig, OtlpExportConfig, OtlpProtocol, OtlpSignal}`: the `observability.otlp` block (endpoint, protocol, headers, signals, batch_seconds) with `OtlpExportConfig::{exports, signal_url}` and `Profile::validate_observability` (http(s) endpoint, non-empty distinct signals, `batch_seconds` 1–3600, header names/values; `grpc` refused as not yet supported).
- `GatewayRoute::fallback_view` — the route as its fallback provider serves it (provider and upstream model swapped, the primary `pricing:` override dropped). `GatewayConfig::validate` checks the fallback exists, differs from the primary, and satisfies the route's pricing and `requires`: `GatewayProfileError::{RouteFallbackProviderNotInRegistry, RouteFallbackIsPrimary, RouteFallbackModelWithoutProvider}`.
- `profile::AuditConfig` under `governance.audit`: `payload_cap_bytes` (default `AuditConfig::DEFAULT_PAYLOAD_CAP_BYTES` = 1 MiB) bounds the request/response body stored whole in `ai_request_payloads`; validation rejects a value under `AuditConfig::MIN_PAYLOAD_CAP_BYTES` (64 KiB). `Profile::payload_cap_bytes()` returns the value or the default when the profile carries no `governance` block.
- `profile::EvaluationProfile` — `evaluation.automatic` (default `false`, `deny_unknown_fields`) declares whether closed sessions are queued for scoring without an operator's click.
- `mcp::{ExecutionSource, Correlation}` (`ExecutionSource` is `in_process | proxy | gateway | hook_claude_code | hook_opencode`), `ArtifactType::ToolResult` (`tool_result`), and the feedback `NormalizedArtifactFact` / `AnalyticsFactKind::Artifact`.
- `CanonicalStopReason` and `CanonicalEvent::MessageStop.raw_finish_reason`: every inbound wire codec surfaces the upstream's own terminal reason.
- `services/evaluation` is on `BUNDLE_ALLOWED_DIRS`, so a bundle carries it into the composed tree.

### Fixed

- Mid-history `system` messages reach Gemini and Anthropic-wire upstreams instead of being dropped: Gemini folds the text as a user part into the neighbouring user turn, the Anthropic block mapper renders `System` as user. Text blocks beside function responses are folded into the Gemini function result (a `[functionResponse, text]` user turn returned `STOP` with an empty part on Vertex). `thinking: {type: adaptive}` parses as on with the budget left to the model and is re-emitted as `adaptive` on the Anthropic wire rather than an `enabled` block with no budget.

## [0.54.0] - 2026-09-16

### Breaking

- **Breaking:** `wire::origin::ClassificationRejection` variants carry `evidence: Box<ClientEvidence>`; `ClassificationRejection::evidence()` is unchanged.
- **Breaking:** `wire::origin::RequestOrigin` gains `attestation: ClientAttestation`; `RequestOrigin::gateway` takes it as a third argument. `ClientKind::from_user_agent_and_body` is removed. Migrate by calling `wire::origin::classify` with a `ClassificationInput`.

### Added

- `wire::origin::{ClientAttestation, NativeMarker, ClientEvidence, ClassificationInput, StainlessHeaders, Classified, ClassificationRejection, classify, native_marker, ua_product}`: the evidence ladder behind `ai_requests.client_attestation`, documented in the module head. `ClientKind::Pi`, `ClientKind::DECLARABLE`, `ClientKind::from_bridge_host_id` / `bridge_host_id` and `ClientKind::from_ua_product`.
- `mcp::connector::{ConnectorConfig, ConnectorIdentity}` (re-exported from `mcp::deployment`): `display_name`, `authorization_params` (validated against `ConnectorConfig::ALLOWED_AUTHORIZATION_PARAMS`) and `identity: userinfo`, which requires the `openid` scope.
- `SecurityConfig::allow_dynamic_client_registration` / `Config::allow_dynamic_client_registration` (default `true`), the profile switch for RFC 7591 registration.

### Fixed

- `wire::origin::ClientKind::OpenCode` serialises as `opencode`.

### Removed

- **Breaking:** `profile::EvaluatorConfig` and `Profile::evaluator` are removed; a profile carrying an `evaluator:` block is rejected as an unknown key.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `bridge::manifest::SignedManifest::{issued_at, not_before}` are `DateTime<Utc>` and `min_bridge_version` is `Option<semver::Version>`; `bridge::manifest::min_bridge_version()` replaces the `MIN_BRIDGE_VERSION` string and `bridge_version_is_supported` takes the floor as `&semver::Version`; `AgentEntry::{provider, model}` are `Option<ProviderId>` / `Option<ModelId>`. Signature verification runs on the raw payload before deserialisation, so the wire bytes are unchanged; migrate fixtures by parsing RFC 3339 strings.
- **Breaking:** `ProviderError` / `ProviderResult` (`Box<dyn Error>`) are replaced by `errors::AiInferenceError` / `AiInferenceResult` on `AiProvider` and by `errors::McpRegistryError` / `McpRegistryResult` on `McpRegistry`, `McpToolProvider` and `McpDeploymentProvider`. Migrate by matching the typed variants; `From<AiError>` covers the AI domain's own failures.
- **Breaking:** the subprocess supervisor (`subprocess::{spawn_supervised, …}`), the guarded HTTP client (`net::client`) and the filesystem path resolvers (`paths::{build, system, storage, web}`, `AppPaths`) moved out of this crate: process spawning lives in `systemprompt_loader::subprocess`, the client in `systemprompt_client::guarded`, path resolution in `systemprompt_config::paths`. `models::subprocess` keeps only the pure identity contract and `models::paths` keeps `PathResolution` and the directory-name constants. Migrate by updating the import paths.
- **Breaking:** `CanonicalRequest` no longer implements `Default`; construct it with `CanonicalRequest::new(model: ModelId, messages, max_tokens)` and the `with_*` setters. `CanonicalRequest::model` is a `ModelId`.
- **Breaking:** `execution::context::propagation` rejects a malformed `x-user-permissions`, `x-context-id` or `x-call-source` header with `ContextPropagationError::InvalidHeader` instead of silently downgrading the request; an absent header still derives the default.
- **Breaking:** typed identifiers replace raw strings on `AgentJwtClaims.subject` (`UserId`), `AiGeneratedFile.id` (`FileId`), `McpServerState { name: McpServerId, status: McpServerStatus }`, `McpRegistry::{list_servers, find_server, server_exists}` (`McpServerId`), `SignedManifest.revocations` (`Vec<ApiKeyId>`), and `services::AgentCardConfig::{security_schemes: Option<HashMap<String, SecurityScheme>>, security: Option<Vec<HashMap<String, Vec<String>>>>}` — a card whose security block is malformed now fails to load instead of being dropped with a warning.
- **Breaking:** `wire::WireParseError::OpenAiResponsesMissingToolCallId` is returned when a Responses API `function_call` carries neither `call_id` nor `id`; an unparseable Responses or Gemini SSE frame yields an `Err` stream item instead of being skipped.
- **Breaking:** `ai::ToolModelConfig` is now defined in `systemprompt_provider_contracts` and re-exported here unchanged. `SearchGroundedResponse.safety_ratings` is `Option<Vec<ai::SafetyRating>>`. Migrate by using the typed struct.
- **Breaking:** `RowParseError` gains `InvalidId { field, source: IdValidationError }` and is no longer `Copy`; a malformed `service_id` on a tool-call row reports the identifier error instead of `Missing`. Migrate by cloning where a copy was relied on.

### Added

- `services::PluginDependency` and `PluginConfig::dependencies` (validated: non-empty name, semver-range `version`, no duplicates); `services::{ExternalMarketplace, ExternalMarketplaceSource}` and `MarketplaceConfig::{allow_cross_marketplace_dependencies_on, external_marketplaces}` (validated: `owner/repo` GitHub repos, https git URLs through the outbound-URL guard, no self-reference, unique names); `ServicesConfig::validate` refuses a plugin dependency on a marketplace the carrying marketplace does not allowlist and declare (or configure locally). `bridge::plugin_bundle::ManifestDependency` is Claude Code's `dependencies` wire shape on `PluginManifest`; `NODE_PACKAGE_FILE`, `NODE_LOCKFILES` and `node_lockfile` are the shared Node-install contract. `ManifestMarketplace` carries both marketplace fields.
- `rate_limits.gateway_per_second` (default `100`) governs the `/v1` gateway route group; `RATE_LIMIT_GATEWAY_PER_SECOND` in the env profile source.
- `RevisionFiles::same_content` compares two file sets by path, bytes and executable bit.
- `managed` module: `RevisionBundle`, `RevisionManifest`, `FileEntry`, `DependencyRef`, `AssetDigest`, `AssetFile`, `RevisionFiles`, `RevisionBundleError` and the `validate_path` / `validate_key` validators — the verified managed-resource revision closure shared by the marketplace, evaluation and scheduler domains (previously `systemprompt_marketplace::managed`).
- `bridge::manifest` is a directory module (`entries`, `managed_mcp`); `wire::canonical::request` likewise (`content`, `options`). Re-exports are unchanged.
- `Config` implements `Debug` by hand, redacting `database_url`, `database_write_url` and `github_token`.
- `extension_migrations!` checksums are xxh64 of the SQL, a specified digest that is stable across toolchains.
- `feedback` module: the consumer-evidence, inventory, verification and analytics contracts shared by the API, the bridge and the evaluator — `ConsumerReceiptRequest` / `ConsumerReceiptResponse`, `ConsumerInstallationPlan`, `FileReadback` / `RuntimeFileReadback`, `ReadbackStatus`, `ReceiptAcknowledgement`, `SessionBindingRequest`, `InvocationConsumerIdentity` / `InvocationResourceAttribution`, `AuthenticatedConsumerDevice`, `InventoryInput` / `InventoryOrigin` / `InventoryMembership` / `InventoryAvailability`, `DependencyVerificationRequest` / `DependencyVerificationManifest` / `VerifiedRevisionManifest`, `NormalizedAnalyticsFact` and its kinds, `RecordedSpend`, `AssessmentOutcome`, `EvaluatorClient` (with host aliases) and `FeedbackContractError`; every request type carries `validate()`.
- `auth::roles_to_string` / `auth::parse_roles`; context propagation emits and reads `x-user-roles` alongside the proxy-verified permissions.

### Changed

- `net::validate_outbound_url` and `is_blocked_ip` additionally refuse `0.0.0.0/8`, `192.0.0.0/24`, `198.18.0.0/15`, `224.0.0.0/4`, `240.0.0.0/4`, `ff00::/8`, NAT64 `64:ff9b::/96` and IPv4-compatible `::a.b.c.d` addresses (judged by the IPv4 table).
- `Profile::is_local_trial` is `false` for a cloud-target profile without a `cloud` section; only a local target defaults to the local trial.
- `ai::execution_plan::TemplateRef` compiles its pattern once.

### Removed

- `McpProvider`, `ServiceLifecycle`, `a2a::AgentAuthentication` (a bare `serde_json::Value` alias), `CreateSessionInput` / `InsertAiFileParams` / `ContextWithStats` struct-literal construction (use their `new` / `with_*` builders), and the `execution::context` publisher hooks (`LogEventPublisher`, `set_log_publisher`, `publish_log`).

## [0.52.0] - 2026-09-14

### Breaking

- **Breaking:** `CanonicalRequest::client_session_id` returns `Result<Option<ClientSessionId>, IdValidationError>` instead of a `String` error.
- **Breaking:** `config::Environment` and `config::VerbosityLevel` are removed. They classified the process from `SYSTEMPROMPT_ENV`, `RAILWAY_ENVIRONMENT`, `NODE_ENV`, `DOCKER_CONTAINER`, `SYSTEMPROMPT_QUIET`, `SYSTEMPROMPT_VERBOSE`, `SYSTEMPROMPT_DEBUG` and `SYSTEMPROMPT_LOG_LEVEL`; the profile's `runtime.environment` and `runtime.log_level` plus the CLI's `-v`/`-q`/`--debug` flags already carry both, and none of those variables is read any more.
- **Breaking:** `config::stable_instance_id` takes the environment lookup closure (`|name| std::env::var(name).ok()` at the composition root) instead of reading `HOSTNAME` itself; `config::default_instance_id` is removed (unused).
- **Breaking:** `BridgeReleasesSpec.token_env` is renamed `token_secret` and names a key in the profile's secrets document rather than a process environment variable. A gateway config still carrying `token_env` is a parse error (`deny_unknown_fields`). On a deployment whose secrets come from the environment, list the variable in `SYSTEMPROMPT_CUSTOM_SECRETS` and name it in `token_secret`.

## [0.51.0] - 2026-09-11

### Breaking

- **Breaking:** `ProviderRegistry::validate` refuses a Vertex endpoint that names a Google Cloud project literally (`ProviderRegistryError::LiteralProjectInEndpoint`). A project id is a tenant identifier and Vertex echoes it in every IAM error the gateway relays, so the catalog carries `projects/{project}` (`services::providers::PROJECT_PLACEHOLDER`) and the credential fills it. `REGION_PLACEHOLDER` is declared beside it and `names_a_project_literally` is the check.
- **Breaking:** `McpDeployment.tool_policy: Option<ToolPolicy>` (serde default, skipped when `None`) is the default decision a bridge-managed client applies to every tool the server exposes; absent means `allow`.

### Added

- `services::providers::{VertexRateCard, VertexRateCardEntry, DocumentedLaunchStage, RETIREMENT_NOTICE_DAYS}` and the embedded `vertex_rate_card.yaml`: per-model pricing plus what Google's documentation says about each entry — `launch_stage`, `released`, `retires_on`, `price_until` and the `docs` URL it was read from. `VertexRateCardEntry::is_supported(today)` is GA (or an explicit preview opt-in) and not retiring within `RETIREMENT_NOTICE_DAYS` (30); `is_retiring`, `VertexRateCard::lookup_id` and `validate` accompany it.
- `services::DiscoveryReport`: what a discovery pass found — `discovered_priced`, `discovered_unpriced`, `priced_not_published`, `explicit_wins`, `retiring` (serde default, so an older report still reads), `failed_publishers` and `ran_at`.
- `bridge::manifest::ManagedMcpServer::{TOOL_POLICY_WILDCARD, policy_for_tool, default_tool_policy}`: `tool_policy` may carry a `*` entry standing for every tool; a tool's decision is its own entry, else the wildcard, else `None`.
- `bridge::profile::BridgeProfile.default_model`, the gateway's configured default when it is one of `models`.
- `schema::gemini_invariants::gemini_declaration_violations` states every rule a Gemini function declaration must satisfy, so a schema that reaches a Gemini or Vertex 400 becomes a corpus entry the sanitizer has to pass rather than an error string it patches around.

### Changed

- `BridgeProfile.models` is the whole advertised catalog (`advertised_model_ids(&[])`), not the Anthropic surface's projection; `providers` still carries the per-provider split the bridge uses for the one host that narrows.

### Fixed

- The Gemini sanitizer closes three shapes it still refused: a JSON-Schema type list beside `anyOf` is split into typed variants so `items` follows the array; a composition variant left untyped by `$ref`/`const` stripping is typed from what it says or dropped; draft-4 tuple `items: [..]` and boolean `items` collapse to the one item object Gemini accepts. Anthropic and OpenAI wires are untouched. The sanitizer is split into submodules under `schema::sanitizer`.

## [0.50.0] - 2026-09-10

### Breaking

- **Breaking:** `SchemaFeatures` gains `loose_items`, whether a provider accepts `items` beside a non-array type and arrays without `items`. Migrate by adding the field to struct literals (`true` for Anthropic and OpenAI, `false` for Gemini).

### Added

- `PluginManifest` accepts the inbound keys Claude Code permits but systemprompt derives from the tree — `skills`, `agents`, `commands`, `mcpServers` — plus `homepage`, `repository`, `license` and `category`. They are read only: none is serialised, so the manifest this crate emits is byte-identical.
- `GatewayConfigSpec.quota_fault_mode` (`QuotaFaultMode`: `open` or `closed`, defaulting to `open`) selects what the gateway does when it cannot evaluate a quota window or read its policy row. It lives in file config rather than in the policy spec because one of the faults it governs is the failure to read that spec.
- `net::client`: `guarded_client` and `guarded_client_builder` build a reqwest client that enforces the SSRF block list at connect time. `GuardedResolver` filters every address a hostname resolves to through `is_blocked_ip` before a socket is opened, and the redirect policy re-runs `validate_outbound_url_with_trust` on each hop, so a scheme downgrade or a name resolving into a blocked range is refused. `GuardedClientConfig` carries the trusted-host allowance, the loopback allowance, the redirect cap (`DEFAULT_MAX_REDIRECTS`, 3) and the timeouts; `GuardedConnectError` says why a connection was refused. `net.rs` becomes the `net` module directory. The crate takes `reqwest` and `tokio` dependencies for this.
- `bridge::manifest::RuleEntry` and `SignedManifest.rules`, with `RuleId` and `RuleName` in `bridge::ids`. The field is skipped when empty, so a manifest carrying no rules is byte-identical to one built before this release.
- `services::rules`: `DiskRuleConfig` is the `rules/<id>/config.yaml` descriptor for a marketplace rule, keyed by `bridge::ids::RuleId`, with `tags` and `hosts`; it serialises as well as deserialises so the importer and the loader share one shape. `RULE_CONFIG_FILENAME` and `DEFAULT_RULE_CONTENT_FILE` (`index.md`, matching skills). `PluginConfig.rules` selects rules per plugin, defaults so an existing plugin config parses unchanged, and is validated like the other component refs.

### Fixed

- The Gemini schema sanitizer moves an `items` schema declared beside `anyOf`/`oneOf`/`allOf` into each array variant that lacks one, infers `type: array` when only `items` is declared, drops `items` from non-array types and gives an untyped array an empty item schema. A tool parameter written that way failed the whole request with `items: field predicate failed: $type == Type.ARRAY`.

## [0.49.0] - 2026-09-09

### Added

- `BridgePolicyConfig.auto_update` (`AutoUpdatePolicy`: `disabled` or `staged`, defaulting to `staged`) and the matching `SignedManifest.auto_update`. Whether an installed bridge keeps itself current is instance policy delivered on the signed manifest, not a client-side preference.
- `subprocess::spawn_owned_supervised` returns an owned child using the existing supervised spawning thread and parent-death handling.
- `Deployment.connector` (`ConnectorConfig`), the outbound personal-account OAuth settings for an external MCP server, validated at config load: a generic connector requires an HTTPS resource, and a client secret requires a client id. It is separate from `external_auth`, which governs inbound access, and is refused on internal servers.

### Fixed

- Kill and reap a spawned child when its ownership cannot be delivered to the caller.

## [0.48.0] - 2026-09-08

### Added

- `TeamsAppConfig.endpoints` (`TeamsEndpoints`) selects the Bot Framework OpenID and token endpoints; defaults to the public cloud.
- `bridge_version_is_supported` refuses a version it cannot parse. It answered `true`, so a bridge reporting a non-semver string passed the `min_bridge_version` floor and the heartbeat `compatible` check on a parse failure nobody saw. Every cargo build carries a semver `CARGO_PKG_VERSION`, so no real build is affected.

## [0.47.0] - 2026-09-06

### Breaking

- **Breaking:** cache-read and cache-write prices are `Option<f64>`. `GatewayConfig` rejects token-priced routes without a declared cache-read rate using `RouteModelCacheRateUndeclared`; explicit `0.0` declares free cache reads. Use `cache_read_rate`/`cache_write_rate` and configure rates on priced models.
- **Breaking:** `CanonicalUsage` is the only usage type. `CapturedUsage`, `CostTokens` and the internal `TokenUsage` builder are deleted, and `ModelPricing::cost_microdollars(&CanonicalUsage)` is the one cost function for both the gateway and the internal agent path — which therefore bills cache tokens now, and reports zero with a warning for an unknown provider instead of fabricating $1/$1 per million. `CanonicalUsage::billable_total` is the single definition of `tokens_used`.
- **Breaking:** every wire's `parse_response` returns `Result<_, WireParseError>`. All four buffered parsers turned a top-level deserialisation failure into an empty canonical response — a successful request with no content and zero usage, and nothing logged. Migrate by propagating the error; per-field `serde(default)` leniency is unchanged, so only a body the wire cannot read at all is an error.
- **Breaking:** `AnthropicStreamState::events_from_sse` replaces the free `events_from_sse`. The function was stateless per frame and so could not know a `tool_use` block had been opened several frames earlier. The state also absorbs the message-id tracking all three callers did by hand. Migrate by threading one state struct instead of a `(buf, msg_id)` tuple.

### Added

- `CanonicalUsage.reasoning_tokens`, parsed on every wire, buffered and streamed: Gemini `usageMetadata.thoughtsTokenCount`, OpenAI responses `usage.output_tokens_details.reasoning_tokens`, OpenAI chat `usage.completion_tokens_details.reasoning_tokens`. Reasoning is a breakdown *of* `output_tokens`, never an addition, so cost needs no per-provider arithmetic. Anthropic `usage.output_tokens_details.thinking_tokens` (adaptive thinking on Claude 5 models) is read the same way, buffered and on the trailing `message_delta`; it is already inside `output_tokens`, so cost is unchanged. `AiResponse` and `StreamChunk::Usage` carry it too, so the internal path records what the gateway records.
- `CanonicalUsage::normalise_reasoning` folds additive reasoning reports into output when the breakdown exceeds output or the wire total exceeds input plus output by that amount. It logs the provider; stream updates retain reported totals for this check.
- `buffered_body_defect` separates "nothing came back" from "the model legitimately produced no text". A JSON array or scalar, an error object delivered under a success status, or an object with neither a non-empty content array nor a usage object is a defect the gateway can reject, instead of defaulting into a well-formed empty turn the audit row records as completed.
- `ModelCapabilities.reasoning` declares that a model emits hidden reasoning tokens, so a reader comparing output against visible text knows why they differ. Declarative only; the runtime guard enforces the accounting.
- `ProviderEntry::upstream_model_for` resolves the upstream name for a request: an operator's route override wins, otherwise the catalog's per-model mapping applies. A route matches a whole glob, so it cannot carry a different upstream name per model, which is what Vertex MaaS needs.
- `net::is_blocked_ip` exposes the SSRF block list for a caller that resolves a hostname itself and must check the DNS answer, rather than having it duplicated.
- `SignedManifest.marketplaces` lists each enabled marketplace the manifest was assembled from as a `ManifestMarketplace` — its id, display name, and the ids of the manifest plugins it carries after the per-user filter. The field is `default` and skipped when empty, so a manifest from a gateway without it deserialises unchanged and every fixture built before it canonicalises to the same bytes; a bridge treats the empty case as one marketplace holding every plugin.
- `MarketplaceAccess.rules` carries attribute-dimension grants beside `roles`. Each `MarketplaceAccessRule` names an extension subject-dimension slug, the values it grants or refuses, and an optional justification, so a marketplace can be scoped to an AD group or a project without inventing a role for it. `rule_type` may not be `role` or `user` — roles keep their own list — and the slug predicate mirrors `RuleType::extension` so ingestion cannot reject what validation accepted.
- `ServicesConfig::enabled_marketplaces` returns every enabled marketplace, ordered by id. The bridge manifest is the union of these, so the enabled set, not a single selection, is what assembly reads.

### Changed

- Several enabled marketplaces no longer require `settings.default_marketplace_id`. The manifest unions them and the authz cascade decides who sees what, so the selector now governs only which single marketplace the public `/marketplace.json` and the CLI's generated file render. Naming a marketplace that does not exist, or one that is disabled, is still an error.

### Fixed

- A marketplace's plugin list in the signed manifest is ordered by id. `marketplace_plugin_configs` iterated the plugin map, so `plugin_ids` came out in hash order and flipped between runs.
- Chat Completions holds the finish reason until stream completion and emits the usage-only chunk before `[DONE]` when requested. Anthropic terminal deltas report accumulated output usage.
- **Breaking (wire semantics):** normalized `input_tokens` excludes cache reads for every provider. Buffered and streaming adapters separate cached tokens from total prompt usage; Anthropic response rendering includes cache counts.
- An explicit `null` no longer blanks a completion. `serde(default)` covers an absent field, not a null, and Vertex MaaS sends `"tool_calls": null` and `"prompt_tokens_details": null` on ordinary completions; either failed the whole `ChatCompletion` and the parser absorbed it as an empty answer with zero tokens billed. The affected fields deserialise through `Option`, and the fallback logs the deserializer's own error with a truncated payload.
- Every terminal signal that silently discarded a tool call is corrected through one rule, `CanonicalStopReason::with_tool_use`: a generic end-of-turn beside a tool call becomes `ToolUse`, and truncation always wins, because a call cut mid-arguments carries unparseable JSON. It applies to openai_chat buffered and streaming, anthropic buffered, gemini and openai_responses — the last two resolved tool use before truncation, so a call cut off at the token cap was reported as runnable.
- Anthropic streaming reports `tool_use` to the client, not only to the audit path. The bytes rendered to the client never passed through the stream tap's accumulator, so the audit read `tool_use` while the client read `finish_reason: "stop"` beside a fully formed tool-call delta and dropped the call.
- Streamed `reasoning_content` on the openai_chat wire is emitted as canonical thinking. The buffered parse already mapped it; the streaming half dropped it, so every thinking model behind an OpenAI-compatible wire lost its trace mid-stream. Content-block indices are handed out in arrival order rather than pinning text at 0, and the reasoning block closes the moment answer text or a tool call begins.
- Gemini's implicit thinking path sends no `thinkingConfig` at all. Sending an implicit budget switched thinking *on* for models Google ships with it off: `gemini-2.5-flash-lite` answered a one-word prompt with 4,373 thought tokens. Google's per-model default is left alone and only `maxOutputTokens` is raised to text plus the model's thinking budget, clamped to the model cap, so default thinking cannot starve the caller's text budget.
- A reasoning model is detected from the catalog's `limits.max_thinking_budget` rather than a hardcoded `gpt-5`/`o1`/`o3`/`o4` prefix list, so a MaaS thinking model gets the output-token ceiling. The prefixes are kept for the families that reason without a catalog budget, and the Responses codec shares the fix.
- A stream that ends with no terminal event states an abort on every inbound surface. The caller previously saw only a closed socket, indistinguishable from a hang, on a turn the gateway had already finished.

## [0.44.0] - 2026-09-02

### Fixed

- **Security:** credential-bearing identity headers are recorded on the gateway audit row by name only. `authorization`, `proxy-authorization`, `x-api-key`, `cookie` and `set-cookie` reach `classify_client_headers` as identity headers, and their values were written verbatim into the audit row and logged with the identity vec at INFO, so a live bearer token leaked into anywhere those logs were pasted. The name is still recorded — that the header was present is the part with audit value.
- **Cost:** the default provider catalog priced `claude-sonnet-5` at $3.00/$15.00 per million against an actual rate of $2.00/$10.00, overstating the cost of every Sonnet 5 request by 50% for every consumer of the seeded registry. Cache read and write rates are corrected with it ($0.20/$2.50).

### Added

- `claude-fable-5-1` in the default provider catalog, alongside the still-served `claude-fable-5`.

## [0.43.0] - 2026-09-01

### Added

- `subprocess::deployment_host` / `is_deployment_host` answer "is this process running on the host its cloud profile describes?" from `SYSTEMPROMPT_DEPLOYMENT_HOST`, falling back to `FLY_APP_NAME`. The question had only one answer before, injected by the Fly platform, so the same image was portable while the routing suppression baked into it was not. An empty value counts as absent.
- `PluginHooksRef::comms` (default `false`) opts a governance-owning plugin into the announcement-drain hooks. They were appended to every plugin that set `hooks.governance`.

### Changed

- **Breaking:** `cowork` is no longer in `bridge::profile::KNOWN_HOSTS`. Cowork is a mode of the Claude desktop app, not a host of its own; both of its sync emitters write into Claude Desktop's directories and now key on `claude-desktop`. A profile or `enabled_hosts` request naming `cowork` is rejected rather than ignored — drop it.
- `opencode` joins `KNOWN_HOSTS`, and that constant is now the single list the gateway accepts from a bridge; it was a private constant in the API route.

## [0.42.0] - 2026-08-31

### Added

- `RecentConversationSummary::context_name`, optional and omitted when absent, so existing readers are unaffected. `ModelShare`, `ConversationGroup` and `BridgeProfileUsage` gain `Default`.
- `GatewayConfigSpec::default_model`, so the client default model is server-driven.

### Changed

- **Breaking:** `CoworkLibraryArtifactRecord`, `CoworkArtifactBundleManifest` and `CoworkArtifactBundleRecord` moved from `bridge::manifest` to `bridge::cowork_artifact`. Migrate by updating the import path; the types and their wire shapes are unchanged.
- `hermes` is a known bridge host.

## [0.41.0] - 2026-08-28

### Added

- `bridge::manifest::CoworkArtifactBundleManifest` and `CoworkArtifactBundleRecord` describe a plugin bundle's `artifacts/manifest.json`.

### Changed

- `ServicesConfig::validate` rejects an enabled plugin, skill or marketplace whose `mcp_servers.include` names a disabled MCP server, and a skill naming an unknown one.

## [0.40.0] - 2026-08-26

### Added

- `SkillConfig` gains an optional `hosts` targeting list consumed by the marketplace bundle emitters.

### Changed

- **Breaking:** `CanonicalRequest::flatten_text` is replaced by `flatten_parts`, returning `(path, text)` pairs (`system`, `messages[i].<role>`, `forwarded.<leaf.path>`) so governance can attribute matches to their true source.

## [0.39.0] - 2026-08-25

### Added

- `ModelGovernance` (`european`, `no_retain`): a data-governance posture declared on a provider entry (`ProviderEntry::governance`) or per model (`ProviderModel::governance`), resolved by `ProviderEntry::effective_governance`.
- `RouteRequirements` on `GatewayRoute::requires`: a route can demand `european` and/or `no_retain` of its target; `GatewayConfig::validate` rejects a route whose reachable provider/model does not satisfy the requirement (`GatewayProfileError::RouteGovernanceUnsatisfied`).

### Changed

- **Breaking:** the three new fields land on structs that are not `#[non_exhaustive]`, so struct-literal construction breaks. Add `requires: None` to `GatewayRoute`, `governance: ModelGovernance::default()` to `ProviderEntry`, and `governance: None` to `ProviderModel`. Deserialization is unaffected — every new key is `#[serde(default)]`.
- **Breaking:** `GatewayProfileError::RouteGovernanceUnsatisfied` is a new variant, so an exhaustive match over the enum no longer compiles.
- A profile that uses `requires:` or `governance:` is rejected by a 0.38 binary: the parent structs carry `deny_unknown_fields`. The compatibility is one-way — 0.38 profiles load on 0.39, not the reverse.

## [0.38.0] - 2026-08-25

### Added

- `text::floor_char_boundary` truncates to a char boundary without panicking on a multi-byte split.

### Changed

- `mime` resolves canonical extensions from a `CANONICAL_EXTENSIONS` table instead of a special-cased branch, so a type and its extension are declared together.

## [0.36.0] - 2026-08-23

### Added

- macOS backend for `subprocess`: `live_pid_is_subprocess` and `is_zombie` now read the target process through `sysctl(KERN_PROCARGS2)` and `proc_pidinfo` rather than returning a fail-closed `false`, so a child spawned by this installation can be recognised — and therefore reclaimed — on Darwin. A child running under Apple's hardened runtime withholds its environment and still never verifies; the `darwin` module documents that gap.
- `subprocess::identity_verification_supported`, reporting whether the running platform can establish a child's identity at all, so callers can distinguish "not ours" from "unknowable here".
- `subprocess::environ_from_procargs2`, the pure parse of the Darwin argument-and-environment blob. It skips `argv` by count rather than scanning past it: entries are matched whole, so a command line such as `env MCP_SERVICE_ID=files …` would otherwise read as a marked environment.

### Changed

- `subprocess` is now a module directory with one file per platform backend. Every public path is unchanged.
- The module documentation no longer claims child supervision is Linux-only. Identity and reap checks work on Linux and macOS; parent-death prevention remains `prctl(PR_SET_PDEATHSIG)` and therefore Linux-only, since macOS offers no equivalent that survives `execve` and the alternatives need cooperation from child binaries this supervisor does not control.

## [0.33.0] - 2026-08-20

### Breaking

- **Breaking:** `SecurityConfig` (and `Config`) gain a `login_page_url: Option<String>` field. Migrate by adding `login_page_url: None` to struct-literal constructions.

## [0.32.1] - 2026-08-19

### Added

- `SystemAdminConfig::email` (`system_admin.email`, typed `Email`, optional in YAML): the explicit owner email `admin bootstrap` uses when it first creates the owner row, replacing the synthesized `{name}@localhost` fallback. Mirrored on runtime `Config` as `system_admin_email`; `Profile::from_env` reads `SYSTEM_ADMIN_EMAIL`.

## [0.32.0] - 2026-08-18

### Breaking

- **Breaking:** The cloud signup/management wire types are removed from `api::cloud`: `Checkout*`, `ProvisioningEvent(_Type)`, `ActivityRequest`/`ActivityData`, `CustomDomainResponse`/`DnsInstructions`/`SetCustomDomainRequest`, `SetExternalDbAccessRequest`/`ExternalDbAccessResponse`, `ListSecretsResponse`, and `CloudLogEntry`/`CloudLogsResponse`. `ApiPaths` loses the checkout/activity constants and the `tenant_events`/`tenant_restart`/`tenant_retry_provision`/`tenant_external_db_access`/`tenant_subscription_cancel`/`tenant_custom_domain` helpers.

### Added

- `McpExtensionId::Tasks` names the `io.modelcontextprotocol/tasks` extension.

### Changed

- Built against `rmcp` 3.1.3; the re-exported `CallToolResult` and related types follow.

## [0.31.0] - 2026-08-18

### Breaking

- **Breaking:** `bridge::manifest::SignedManifest` no longer carries a `signature` field; the manifest endpoint returns the new `SignedManifestEnvelope { payload, signature }`, where `payload` is the manifest's JCS-canonical JSON signed byte-for-byte. Migrate by verifying the signature over `payload` before deserialising it.

### Added

- `bridge::manifest::MANIFEST_SCHEMA_VERSION` and `SignedManifest::min_schema_version` declare the oldest schema level that can safely consume a manifest, so consumers refuse with an upgrade message instead of a signature error when a semantic break lands.

## [0.30.1] - 2026-08-07

### Added

- `ai::ToolCallResult` carries the tool result's wire `_meta` (`meta` field + `with_meta`), so execution state can reconstruct a faithful `CallToolResult`.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `ExecutionMetadata::to_meta` is replaced by `to_object`, which returns the bare field map. On the wire the fields now travel under the new `artifacts::EXECUTION_META_KEY` (`io.systemprompt/execution`); `ToolResponse` remains the storage envelope for persisted artifacts and no longer appears on the wire.
- **Breaking:** `ToolResponse::schema()` is removed. The storage envelope must not be advertised as a tool's wire schema — advertise the typed artifact's schema via `McpOutputSchema::validated_schema()` instead.

### Added

- `mcp::ClientProfile` captures what a client declared during `initialize` — protocol version, implementation name, negotiated extensions — with `supports_ui` and `supports_structured_content` deciding which wire pieces it can accept.
- `CliArtifact::text_body` returns the plain-text body of text-bearing variants.
- `gateway.bridge_releases` (`BridgeReleasesSpec`) configures the desktop-bridge self-updater feed: source repo, token env-var name, tag prefix, optional pinned version, and the platform→asset map. Absent means the update endpoints report "not configured" and bridges never see an update.
- `services::BridgePolicyConfig` (`bridge_policy:` in a services YAML) and `SignedManifest::allow_claude_ai_connectors` carry the instance policy that re-allows claude.ai first-party connectors under the bridge's managed-MCP enforcement. The field is `#[serde(default)]`, so manifests from older servers still verify.

### Changed

- `text/html;profile=mcp-app` is defined once as `mcp::MCP_APP_MIME_TYPE`; `mcp::apps::RESOURCE_MIME_TYPE` aliases it.

### Fixed

- `GatewayConfig::validate` costs a rewrite route by its `upstream_model` rather than by pattern-matching the catalog. A route such as `model_pattern: gemini-*` rewritten to a priced `gpt-oss-120b` dispatches every request to that one model and bills correctly at runtime, but was rejected at boot with `RouteReachesNoPricedModel`; an unpriced or catalog-absent upstream model is still rejected.

## [0.29.0] - 2026-08-05

### Added

- `AiRequestBuilder::with_system_prompt` sets the request's system prompt.

## [0.28.0] - 2026-07-31

### Breaking

- **Breaking:** `CanonicalRequest` gains `forwarded_surface: ForwardedSurface`, holding every string in the bytes about to be forwarded upstream. `CanonicalRequest::flatten_text` and `message_units` include it, so a scanner reading either covers content the canonical form cannot represent. Migrate by adding `forwarded_surface: ForwardedSurface::default()` at each construction site; a caller that does not send through the gateway leaves it empty. `CanonicalRequest` now derives `Default`.
- **Breaking:** `wire::anthropic::event_from_sse` is replaced by `events_from_sse`, which returns a `Vec<CanonicalEvent>` rather than an `Option`. One `message_delta` frame carries both the terminal `stop_reason` and the final cumulative `usage`, and the old signature could return only one of the two — it returned the stop and dropped the usage, which is the sole place Anthropic reports real token counts for a stream. Migrate by iterating the returned events instead of matching one option.
- **Breaking:** `ModelPricing` gains `cache_read_per_million` and `cache_write_per_million`. A struct built by literal needs the two extra initialisers; `..ModelPricing::default()` preserves today's arithmetic. Both are `#[serde(default)]`, so a catalog written before this release still parses — its cached tokens simply bill at zero until rates are supplied.
- **Breaking:** `OAuthRequirement` gains `ema: bool` (`#[serde(default)]`), declaring the MCP Enterprise-Managed Authorization extension on a server's protected-resource metadata.
- **Breaking:** `CanonicalEvent::UsageDelta` carries a `CanonicalUsageUpdate` rather than a `CanonicalUsage`. The new type holds four `Option<u32>` counts, so "the frame never stated this" and "the frame reported zero" stop being the same value; `apply_to` folds an update onto a running `CanonicalUsage` and rederives the total, and `is_empty` reports a frame that stated nothing. The streaming codecs emit `None` for a count their frame omits — Anthropic's `message_delta` typically states `output_tokens` alone.

### Added

- `wire::inspect`: `string_leaves` collects every string in a JSON body, `sse_string_leaves` does the same across concatenated SSE frames under one shared budget, and `SurfaceBudget` bounds the walk on depth, leaf count, total bytes, and per-leaf size. The walk is iterative — a recursive one over caller-controlled JSON is a stack-overflow primitive well inside the body limit — and a budget stop marks the result truncated rather than reporting a complete surface.
- `wire::anthropic::strip_user_id` removes `metadata.user_id` from a request body object, dropping `metadata` once it empties rather than sending `{}`. Both the canonical and byte-passthrough lanes strip through this one function.
- `ModelPricing::is_billable` reports whether rates can produce a non-zero bill: a token model needs both an input and an output rate, while an image model prices per image and is legitimately zero on both token rates.
- Gateway validation requires billable route overrides or usable prices for every matched registry model. It returns `RouteModelUnpriced` or `RouteReachesNoPricedModel` when those requirements fail.
- `McpExtensionId::EnterpriseManagedAuth` names `io.modelcontextprotocol/enterprise-managed-authorization`, previously spelled as a bare string constant at each use site.
- The default provider catalog carries cache read and write rates on every Anthropic, OpenAI, and Gemini model, adds `claude-opus-5`, `claude-sonnet-5`, `claude-fable-5`, and `claude-haiku-4-5`, and gives the dated model ids `aliases` so `claude-opus-4-5` and `claude-opus-4-5-20251101` resolve to one entry. Sonnet 4.6's context window and output ceiling are corrected to 1M/128k.
## [0.27.0] - 2026-07-29

### Breaking

- **Breaking:** `AppPaths::from_profile` and `SystemPaths::from_profile` take a `PathResolution`; derive it with the new `Profile::path_resolution()`. Cloud profiles resolve lexically — container paths are no longer canonicalized against the local filesystem — and `PathError` gains `NotAbsolute` for a relative path under lexical resolution.
- **Breaking:** `default_bootstrap_jobs()` no longer includes `database_cleanup`; deployments relying on the boot-time sweep must list it in `scheduler.bootstrap_jobs` explicitly.
- **Breaking:** `SchedulerConfig::with_system_admin()` sets `enforce` on `cleanup_anonymous_users`, `cleanup_empty_contexts`, and `database_cleanup`, matching the jobs' new observe-by-default behaviour.

### Added

- `JobConfig.parameters` (`#[serde(default)]`, string map) with a `with_parameters` builder; the field rustdoc tables the keys the core jobs read.
- `RequestScope`: per-request scoping identity (ordered key/value pairs) carried from middleware to the scoped database transactions in `systemprompt-database` — the transport for pooled multi-tenancy dimensions such as the requesting user's organization.

## [0.26.0] - 2026-07-28

### Breaking

- **Breaking:** `ChartArtifact` serializes `chart_type`, `title`, `x_axis_label`, `y_axis_label`, `x_axis_type`, and `y_axis_type` with the payload, and the fields are public. They were `#[serde(skip)]` and only ever surfaced through the schema's `x-chart-hints` block, which nothing on the stored-artifact path read. The `x-chart-hints` block is gone from `to_schema`; the fields appear in `properties` instead. Payloads stored before this release deserialize to the defaults.
- **Breaking:** `DashboardArtifact.hints` serializes with the payload and is public, and `DashboardHints::generate_schema` is deleted along with the schema's `x-dashboard-hints` block — layout travels in the artifact itself rather than in a side channel the renderer never received.
- **Breaking:** canonical thinking content gains `id` and `encrypted_content`; thinking block kinds gain `id`, and events gain `EncryptedContentDelta` for Responses reasoning blobs. Initialize optional fields with `None` and handle the added event variant.

### Added

- `SectionType::Text`, `TextSectionData`, `TimelineSectionData`, and `TimelineEvent`: the free-text and timeline section bodies the dashboard renderer now consumes. `Timeline` existed in the taxonomy but had no data shape.

### Fixed

- Gemini thought flags and signatures map to canonical thinking and streamed thinking/signature deltas. Replay emits signed thought parts; thinking-enabled requests set `includeThoughts`.
- The Anthropic upstream body never carries an unsigned thinking block. Anthropic rejects a replayed thinking block without its signature; a block arriving signatureless (cross-provider history, or a client that dropped it) is now omitted — and a message reduced to zero blocks is dropped rather than sent empty — degrading reasoning continuity instead of failing the request.
- OpenAI Responses reasoning items are emitted one per `Thinking` part with their provider `id` and `encrypted_content`, and reasoning-enabled request bodies send `store: false` so encrypted reasoning content is returned for stateless replay. A `Thinking` part with no provider id emits nothing rather than a malformed item.
- The Anthropic upstream request body no longer carries the gateway's vendor-extension fields. `build_request_body` shared its block renderer with the client-facing render, so `signature` on `tool_use` and `structuredContent`/`_meta` on `tool_result` — fields the gateway adds for its own clients — went to the real Anthropic API, which rejects unknown keys in content blocks. The client-facing `content_to_anthropic_block` still emits them; the upstream body does not.
- Gemini `functionResponse.name` carries the declared function name rather than the gateway-minted `tool_use` id. Gemini's function call has no id, so the canonical `ToolResult` only holds the minted one; the encoder now recovers the name from the matching `ToolUse` earlier in the same replayed history, falling back to the id only when no match exists.

## [0.25.0] - 2026-07-27

### Added

- `CanonicalRequest::latest_message_text` flattens the newest message of a role, and `CanonicalRequest::message_units` flattens the system prompt and each message into its own string. A safety scanner that judges `flatten_text` re-reads the whole conversation on every turn, and a detector that slides a window over it sees two unrelated messages as one; these are the primitives that let a caller scope to the newest turn and respect message boundaries.
- `systemprompt_models::mime` centralizes MIME mapping. `from_path` and `from_extension` return the essence, `http_content_type` adds text charsets, `extension_for` handles aliases and parameters, and `essence_of` removes parameters.
- `subprocess::spawn_supervised` starts children from a dedicated thread and configures Linux `PR_SET_PDEATHSIG` with SIGTERM. The thread remains alive because the kernel associates the death signal with the forking thread.

### Changed

- Child supervision is documented as Linux-only, matching where the server runs. The identity and reap checks read `/proc` and the death signal is `prctl`; on other platforms `live_pid_is_subprocess` now logs a WARN naming the consequence — the process will not be signalled and must be stopped by hand — instead of returning `false`.

## [0.24.0] - 2026-07-26

### Breaking

- **Breaking:** `McpToolResultMetadata::to_meta`/`from_meta` and `ExecutionMetadata::to_meta` use `rmcp::model::MetaObject` instead of `rmcp::model::Meta`, which rmcp 3.0 demoted to a deprecated alias. Migrate by renaming the type at call sites; construction and `Deref` behaviour are unchanged.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** `CardSection.content` is a `serde_json::Value` rather than a `String`, so a card section can carry structured data that serializes as real nested JSON instead of a JSON-encoded string. Migrate by building sections with `CardSection::new` (unchanged, wraps a string) or the new `CardSection::value`, and by reading the display form through `CardSection::content_display()`.
- **Breaking:** `AgentSkillConfig` and `AgentCardConfig.skills` are removed. A2A `card.skills` has been computed at serve time from `metadata.skills` and the on-disk skill catalog since the catalog refactor, so authoring the field was already a no-op. Migrate by deleting `card.skills` from agent YAML.

### Added

- `ApiPaths::GATEWAY_PUBLIC_BASE` (`/api/public/gateway`), the unauthenticated gateway path prefix.
- `JobConfig.enforce` (default `false`) and `JobConfig::with_enforce`, the opt-in for destructive scheduler-job actions.

## [0.22.0] - 2026-07-20

### Added

- `mcp::apps` provides typed bindings for the MCP Apps extension (SEP-1865): `UiMethod`, `McpUiToolMeta`, `SizeChangedParams`, `UiMessageParams`, `UiInitializeParams`, the extension constants, and `ui_method_js_constants` for projecting method names into browser code.

### Fixed

- `McpCspDomains` serializes to the `connectDomains`, `resourceDomains`, `frameDomains`, and `baseUriDomains` field names the MCP Apps schema defines, so hosts apply the declared content-security policy.

### Breaking

- **Breaking:** `ServerConfig.trusted_proxies` is now `Vec<IpNet>` (was `Vec<String>`), parsed and validated when the profile loads; an invalid CIDR entry fails boot. Migrate by expressing entries in CIDR notation.
- **Breaking:** `SecurityHeadersConfig.frame_options` is now the `FrameOptions` enum (was `String`). Migrate by using `DENY` or `SAMEORIGIN`.

### Changed

- Profile validation rejects URL fields that are not `http(s)` and CORS origins that include a path, query, or fragment.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.21.0] - 2026-07-16

### Added

- `none_if_blank` normalizes optional env- or flag-sourced values, treating blank and whitespace-only strings as absent.

### Fixed

- `Secrets::parse` drops empty and whitespace-only string entries alongside nulls, so blank provider keys no longer count as configured.

## [0.20.0] - 2026-07-15

### Breaking

- `UserContext` and `UserContextWithStats` gain a `kind: ContextKind` field; struct-literal constructions and exhaustive destructurings must add it. `ContextKind` (`User` | `CliSession`) is the new discriminator for `user_contexts` rows.

### Added

- Optional `sqlx` feature deriving `sqlx::Type` for DB-persisted enums (`ContextKind`), so compile-time-verified queries decode them directly.

## [0.19.0] - 2026-07-02

### Breaking

- rmcp is upgraded to 2.x; helpers that traffic in tool-result content (`ToolResultFormatter`, `CallToolResultExt`) now operate on `rmcp::model::ContentBlock` in place of the removed `Content`/`RawContent` pair. Migrate matches on `content.raw` to match `ContentBlock` directly (the enum is `#[non_exhaustive]`, so include a `_` arm).
- The minimum supported Rust version is 1.94.

### Added

- `SignedManifest.artifacts`: a signed manifest section of Cowork Artifacts-library HTML documents (`ArtifactEntry`, keyed by the new `LibraryArtifactId`). These are Cowork-native library documents, distinct from the in-chat MCP artifacts.
- `DiskArtifactConfig` (`services/artifacts/<id>/config.yaml`) describing an on-disk artifact: id, owning `plugin_id`, `mcp_tools`, HTML content file, and enablement.
- `MarketplaceConfig.artifacts`: an include list scoping which artifacts a marketplace ships.

## [0.17.0] - 2026-06-24

### Breaking

- `JobConfig.owner` is now `Option<UserId>` and `JobConfig::new` no longer takes an owner; a job with no owner runs as the profile `system_admin`. Migrate by calling `JobConfig::new(name)` and adding `.with_owner(id)` only where a specific owner is required.
- `SchedulerConfig::with_system_admin` no longer takes a `&SystemAdmin` argument. Migrate by calling `SchedulerConfig::with_system_admin()`.

### Added

- `SlackAppConfig` and `TeamsAppConfig` service-configuration blocks for the Slack and Teams messaging surfaces.
- Gateway routes accept an optional `when` block (`RouteMatch`) of request-shape predicates — `requires_tools`, `min_tools`, `thinking`, `min_reasoning_effort`, `stream`, `min_input_tokens`, `response_format` — that narrow a route beyond its model glob. A route without a `when` block matches purely on model name, exactly as before. Contradictory predicate sets (a zero `min_tools`, or `requires_tools: false` with a positive `min_tools`) are rejected during profile validation.

## [0.16.1] - 2026-06-22

### Added

- `SecurityConfig.id_jag_ttl_secs` and `Config.id_jag_ttl_secs` set the lifetime of minted ID-JAG assertions; defaults to `DEFAULT_ID_JAG_TTL_SECS` (300s).
- `TrustedIssuer` gains `typ_allowlist`, `allowed_client_ids`, and `can_issue_id_jag` for the Enterprise-Managed Authorization (EMA) flow. All default to empty/false, so existing profile YAML is unaffected.

## [0.16.0] - 2026-06-22

### Breaking

- Error enum tuple variants that wrapped a bare message string are now struct variants with a named `message` field; match arms and constructors change from `Error::Foo(msg)` to `Error::Foo { message: msg }`.
- The minimum supported Rust version is 1.88.

### Added

- `services::frontmatter::split_frontmatter` and `Frontmatter`: line-anchored YAML frontmatter splitting, the canonical parser for every frontmatter consumer in the workspace.
- `mcp::ExternalAuth` plus `Deployment.external_auth`/`headers` and `McpServerConfig.external_auth`/`headers`: an external MCP server declares a relative `token_endpoint` accessor from which core resolves a per-user third-party bearer to inject in place of the systemprompt credential. `McpServerConfig::call_url` returns the configured remote endpoint for external servers and the gateway-derived URL otherwise. `external_auth`/`headers` are rejected on `internal` servers at config-load time.

### Fixed

- `strip_frontmatter` no longer treats `---` sequences inside the body — markdown table separator rows, horizontal rules, or mid-line dashes — as frontmatter delimiters; content that does not open with a `---` line is returned unchanged. Previously a frontmatter-less document containing a table separator row lost everything up to that row.

## [0.14.1] - 2026-06-01

### Removed

- `services::ai::AiProviderConfig.default_image_resolution` is removed. The field was parsed and stored but never read by any provider client; image resolution is governed by `ModelCapabilities.image_resolution_config` on the registry model.

## [0.14.0] - 2026-06-01

### Breaking

- Adds `profile.providers` (`ProviderRegistry`, `ProviderEntry`, `ProviderModel`, `WireProtocol`) as the single source of upstream connectivity and the model catalog. `GatewayConfig` drops its embedded catalog — only `routes` and `default_provider` remain — and the standalone `profile/gateway/catalog.rs` / `GatewayModel` are removed; model identity, aliases, `upstream_model`, pricing, capabilities, and limits now live on `ProviderModel`. `ProviderRegistry::validate` is the authority for connectivity (unique provider names, SSRF-guarded endpoints, globally-unique model ids/aliases).
- Adds the provider wire codecs and the provider-neutral canonical model under `wire/` (`wire::{anthropic, openai_chat, openai_responses, gemini, canonical}`), folding in the former `systemprompt-ai-wire` crate. Buffered Anthropic, OpenAI Chat, and OpenAI Responses replies parse into typed `#[derive(Deserialize)]` structs.
- `services::ai::AiConfig` references providers by `ProviderId` and no longer carries connectivity; `validators::ai` validates the AI config's references against the registry.

### Added

- The canonical model carries provider evidence and accounting uniformly: `CanonicalResponse` gains `grounding` (`Grounding` / `GroundedSource` — web-search sources and the queries that produced them), `code_execution` (`CodeExecutionOutput`), and `raw_finish_reason`; `CanonicalUsage` gains `cache_read_tokens`, `cache_creation_tokens`, and `total_tokens`; `CanonicalRequest` gains `presence_penalty`, `frequency_penalty`, and a `code_execution` flag; and `ImageSource` gains an optional `detail` (`ImageDetail`) with `ImageSource::Url` now a struct variant. Each `wire::*` codec extracts these fields from the corresponding provider format.

## [0.13.1] - 2026-06-01

### Added

- The gateway profile config gains an optional `default_provider: Option<ProviderId>` on `GatewayConfigSpec` / `GatewayConfig`. `GatewayConfig::resolve_route` returns the explicit route match or a synthesized catch-all route to the default provider as a `Cow<GatewayRoute>`, `is_model_exposed` reports every model as exposed while a default provider is set, and `GatewayConfig::validate` rejects a default provider absent from the catalog via the new `GatewayProfileError::DefaultProviderNotInCatalog` variant.

### Changed

- `bridge::plugin_bundle` now holds `PluginManifest` and the bundle well-formedness predicate (moved from `entry/api`) as the single definition shared with the bridge and CLI.

## [0.13.0] - 2026-05-28

### Breaking

- `MarketplaceConfig.mcp_servers` is now `PluginComponentRef { source, include, exclude }` instead of a flat `Vec<String>`. Tenants must rewrite YAML from `mcp_servers: [a, b]` to `mcp_servers: { source: explicit, include: [a, b], exclude: [] }`. The flat-list form is rejected at config-load time with a serde "expected struct, found sequence" error. `ServicesConfig::validate_marketplace_bindings` now reads `marketplace.mcp_servers.include` and resolves each id against the top-level `services.mcp_servers` catalogue.
- All remaining entity-id reference lists across the services config now use `PluginComponentRef` for shape uniformity: `PluginConfig.mcp_servers`, `PluginConfig.content_sources`, `SkillConfig.mcp_servers`, `SkillConfig.assigned_agents`, `DiskAgentConfig.mcp_servers`, `DiskAgentConfig.skills`, `AgentMetadataConfig.mcp_servers`, `AgentMetadataConfig.skills`, `bridge::manifest::AgentEntry.mcp_servers`, and `bridge::manifest::AgentEntry.skills`. Authoring YAML must move from flat lists (`mcp_servers: [a, b]`) to the object form (`mcp_servers: { include: [a, b] }`). `PluginComponentRef` now derives `PartialEq`/`Eq` so it can appear inside `#[derive(PartialEq)]` runtime info structs.
- `TaskMetadata.extensions` is now `serde_json::Map<String, Value>` instead of `Option<…>`. The field is `#[serde(flatten)]`, under which `skip_serializing_if` is a no-op and a flattened `Option<Map>` always deserialises back to `Some({})` — so the previous type could never round-trip (`None` became `Some({})`). An empty map carries the same "no extensions" meaning and round-trips cleanly. Callers reading the field drop the `Option` (`metadata.extensions` is the map directly); `with_extension` is unchanged.

### Changed

- `bridge_manifest::manifest()` now scopes the manifest's skills, agents, mcp_servers, and plugins to the active marketplace's `MarketplaceConfig.<entity>.include` lists before RBAC filtering. `MarketplaceConfig` was previously parsed but unused at manifest time. Empty `include:` preserves the global-list fallback for backwards compatibility. All four catalogues are now uniformly authored as `PluginComponentRef` on `MarketplaceConfig`.
- `mcp::Deployment.endpoint` is now `Option<String>`. The struct gains a `validate(name)` method that rejects absolute URLs for `internal` servers; `ServicesConfig::validate` invokes it for every entry in `mcp_servers`. `external` servers continue to accept absolute upstream URLs.
- `AgentCardConfig::skills` is now `#[serde(default, skip_serializing)]` and deprecated. The A2A `card.skills` view is computed at serve time by joining `agent.metadata.skills` against the on-disk `services/skills/` catalog; authored `card.skills:` arrays in agent YAML are tolerated for one release (so downstream repos can land their YAML cleanup separately) but are ignored. `AgentConfigValidator` no longer requires `card.skills[].id` to resolve on disk — only `metadata.skills` ids are validated. See root CHANGELOG.

### Added

- `profile::GATEWAY_REQUIRED_RESOURCE_AUDIENCES` (currently `["hook"]`) names the audience strings the gateway's grant paths hard-require to appear in `security.allowed_resource_audiences`. `Profile::validate` now rejects bootstrap with a one-line error per missing entry, so deployments whose profiles haven't opted into the internal `hook` audience fail at startup instead of returning 400 `invalid_target` on the first bridge `client_credentials` hook-scope request.

## [0.12.0] - 2026-05-27

### Breaking

- `JwtClaims.department` and `AuthzRequest.department` removed; replaced by `attributes: BTreeMap<String, serde_json::Value>`. Token issuers populate the bag with namespaced keys (`acme.desk`, `boeing.clearance`); extension hooks read `req.attributes.get("your.key")`.
- `JwtUserContext.department` removed; `attributes: BTreeMap<String, serde_json::Value>` added so the gateway path forwards them onto every `AuthzRequest`. `JwtUserContext.roles: Vec<String>` narrowed to a single `role: Permission`.
- `SessionParams.department: Option<String>` replaced by `attributes: BTreeMap<String, serde_json::Value>`.
- `AuthzContext` enum replaced with `{ kind: Cow<'static, str>, payload: serde_json::Value }`. Core mints three kinds — `"none"`, `"gateway.invocation"` (`{ "model": ... }`), `"mcp.tool_call"` (`{ "tool": ... }`) — via `AuthzContext::none()` / `gateway_invocation(&ModelId)` / `mcp_tool_call(&McpToolName)`. Tenants extend via `AuthzContext::extension(kind, payload)`. Typed accessors `gateway_invocation_model()` / `mcp_tool_call_tool()` return `None` on kind mismatch.
- `AccessControlConfig.departments` and `RuleEntry.departments` removed; the exported `DepartmentEntry` type is gone. YAML files with top-level `departments:` or per-rule `departments:` arrays are rejected by `deny_unknown_fields`. `IngestReport.departments_declared` removed.
- `Profile.gateway` is now `Option<GatewayState>` (enum `Spec(GatewayConfigSpec) | Resolved(GatewayConfig)`); runtime read paths call `GatewayState::resolved() -> Option<&GatewayConfig>`. The on-disk `gateway.catalog_path: <path>` field is removed — write `gateway.catalog: { path: "..." }` for the file-backed form or `gateway.catalog: { providers: [...], models: [...] }` for the inline form. The runtime `GatewayConfig` loses `Deserialize` / `schemars::JsonSchema` and is constructed only via `GatewayConfigSpec::resolve(profile_dir)`.
- `ServicesConfig.content` field removed; `services/content/config.yaml` is loaded directly. The `pub mod content` declaration is gone; the loader aggregator no longer wraps the file under a `content:` key.

### Added

- `AuthzContext::{NONE_KIND, GATEWAY_INVOCATION_KIND, MCP_TOOL_CALL_KIND}` const literals and `AuthzContext::extension(kind, payload)` constructor for tenants minting their own enforcement-site kinds.
- `GatewayConfigSpec`, `GatewayCatalogSource`, `GatewayState` public types exported from `systemprompt_models::profile`, mirroring the existing `GatewayPolicySpec` / `GatewayPolicyConfig` pattern in the AI domain.

## [0.11.0] - 2026-05-20

### Breaking
- `JwtAudience::Cowork` renamed to `JwtAudience::Bridge`; `as_str()` now returns `"bridge"`. Migrate by re-issuing JWTs minted under the old name; tokens with the previous audience no longer validate.

### Added
- `JsonSchema` derives across the profile config tree (`profile/{security,governance,runtime,gateway,server,cloud,site,paths,...}`) so profiles can be introspected and validated against a generated schema.
- `auth::enums` adjustments to align audiences with the Service-JWT sync handshake.

## [0.4.3] - 2026-04-29

### Added
- `JwtAudience::Cowork` variant on `auth::enums`, covered by `as_str` and `FromStr`.
- `SecretsBootstrap::manifest_signing_secret_seed` accessor returning `Result<[u8; 32], _>`.

### Fixed
- `Secrets::parse` strips JSON `null` values from the root object before deserialization, so literal `"openai": null` and `"gemini": null` no longer fail with `invalid type: null, expected a string`.

## [0.2.3] - 2026-04-20

### Added
- `CloudConfig::is_local_trial` and `Profile::is_local_trial` predicate identifying local-trial profiles (no `cloud` block, `tenant_id` starts with `local_`, or `validation` is `Warn`/`Skip`).

## [0.2.0] - 2026-04-15

### Breaking
- **Breaking:** `ServicesConfig.web` is now `Option<WebConfig>` using the full `systemprompt_provider_contracts::WebConfig` type. Migrate by replacing `WebConfig { branding: BrandingConfig { site_name, logo_url, primary_color } }` constructors with the full provider-contracts `WebConfig`.
- **Breaking:** `ServicesConfig` and `PartialServicesConfig` now use `#[serde(deny_unknown_fields)]`. Migrate by removing any unknown keys from services configuration.

### Added
- `ContentConfig` wrapper at `services::content::ContentConfig`.
- `SkillsConfig` as a first-class field on `ServicesConfig`.
- `content_sources` binding field on `PluginConfig`.
- `ServicesConfig::validate` enforces plugin bindings (agents, mcp_servers) and skill map-key integrity.

### Removed
- `services::web` stub module.
- `FullWebConfig` and `WebBrandingConfig` aliases from the crate root.

### Fixed
- Removed 15 forbidden `///` doc comments from `macros.rs` per project coding standards.

## [0.1.23] - 2026-04-14

### Added
- `a2a::methods` module exposing A2A v1.0.0 JSON-RPC method name constants (`SendMessage`, `SendStreamingMessage`, `GetTask`, `CancelTask`, `SubscribeToTask`, `GetExtendedAgentCard`, and the four push notification config methods).

## [0.1.21] - 2026-04-02

### Added
- `ApiPaths::SYNC_BASE` and `ApiPaths::ANALYTICS_BASE` constants.
- `CloudEnterpriseLicenseInfo` struct for domain-based enterprise licensing.
- Optional `enterprise` field on `UserMeResponse` with `#[serde(default)]`.
- `EnterpriseLicenseInfo` type alias.

### Changed
- `ServiceCategory::base_path` and `ServiceCategory::matches_path` use `ApiPaths` constants instead of hardcoded strings.

## [0.1.20] - 2026-03-20

### Breaking
- **Breaking:** `AiProvider` trait streaming methods now return `StreamChunk` instead of `String`. Migrate by matching on `StreamChunk::Text` / `StreamChunk::Usage` at call sites.

### Added
- `StreamChunk` enum with `Text` and `Usage` variants for typed streaming responses.
- `cache_read_tokens`, `cache_creation_tokens`, and `finish_reason` fields on `StreamChunk::Usage`.

## [0.1.19] - 2026-03-05

### Changed
- CLI artifact moved from `cli.rs` to a `cli/` module directory with `mod.rs` and `conversion.rs`.
- All artifact types (`Audio`, `Card`, `Chart`, `Cli`, `CopyPasteText`, `Dashboard`, `Image`, `List`, `Table`, `Text`, `Video`) expose an `ARTIFACT_TYPE_STR` constant, and `ArtifactType::Display` uses them in place of hardcoded strings.

## [0.1.18] - 2026-02-19

### Added
- `DiskAgentConfig` struct for on-disk `services/agents/{name}/config.yaml` parsing, with `validate` and `to_agent_config` methods.
- `AGENT_CONFIG_FILENAME` and `DEFAULT_AGENT_SYSTEM_PROMPT_FILE` constants.
- `DiskAgentConfig::system_prompt_file` helper with default fallback.
- `PathsConfig::agents` path helper for agent directory resolution.

## [0.1.17] - 2026-02-19

### Added
- `HookEvent` enum with ten variants (`PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `SessionStart`, `SessionEnd`, `UserPromptSubmit`, `Notification`, `Stop`, `SubagentStart`, `SubagentStop`).
- `HookCategory` enum (`System`, `Custom`) defaulting to `Custom`.
- `DiskHookConfig` struct for on-disk `services/hooks/{id}/config.yaml` parsing with typed `HookEvent` and `HookCategory` fields.
- `HOOK_CONFIG_FILENAME` constant.
- `HookEventsConfig::matchers_for_event` method bridging struct fields and the `HookEvent` enum.
- `post_tool_use_failure` field on `HookEventsConfig`.
- `McpServerType` on `McpServerConfig` and a `remote_endpoint` field for external MCP servers; `McpServerType` derives `Default` (= `Internal`) and `Copy`.

### Changed
- `parse_permissions` uses `map` + `collect` instead of `filter_map` that silently swallowed errors.

## [0.1.16] - 2026-02-18

### Added
- `DiskSkillConfig` struct for on-disk `config.yaml` skill format with a `content_file` method.
- `strip_frontmatter` shared utility for stripping markdown YAML frontmatter.
- `SKILL_CONFIG_FILENAME` and `DEFAULT_SKILL_CONTENT_FILE` constants.
- `PluginVariableDef` struct with `name`, `description`, `required`, `secret`, and `example` fields.
- `variables`, `license`, and `depends` fields on `PluginConfig`.

## [0.1.15] - 2026-02-17

### Breaking
- **Breaking:** `PluginComponentRef.source` is now `ComponentSource` and `PluginComponentRef.filter` is now `Option<ComponentFilter>`. Migrate by replacing string literals with the new enum variants.

### Added
- `ComponentSource` enum (`Instance`, `Explicit`) replacing raw string source fields on `PluginComponentRef`.
- `ComponentFilter` enum (`Enabled`) replacing raw string filter fields on `PluginComponentRef`.
- `PluginConfig`, `PluginConfigFile`, `PluginComponentRef`, `PluginScript`, and `PluginAuthor` types.
- `HookEventsConfig`, `HookMatcher`, `HookAction`, and `HookType` types for Claude Code hook configuration.
- `plugins` path accessor on `ProfilePaths`.

## [0.1.14] - 2026-02-11

### Added
- `external_database_url` and `internal_database_url` fields on `Secrets`.
- `Secrets::load_from_path` for loading secrets from an arbitrary file path.
- `Secrets::effective_database_url` resolving the correct URL based on the external access flag.
- `external_database_url` and `internal_database_url` support in `SecretsBootstrap` env var loading and key lookup.

## [0.1.13] - 2026-02-11

### Added
- `allow_registration` field on `SecurityConfig` (default `true`) controlling WebAuthn passkey registration visibility.
- `allow_registration` field on `Config`, wired from profile security settings.

## [0.1.12] - 2026-02-10

### Added
- `SecurityHeadersConfig` struct with configurable HSTS, frame options, content type options, referrer policy, permissions policy, and CSP.
- `security_headers` field on `ServerConfig` and `Config`.
- `refresh_token` grant type in `OAuthServerConfig::supported_grant_types`.

### Changed
- `RouteClassifier` no longer special-cases `/vite.svg` for static asset detection.

## [0.1.10] - 2026-02-08

### Added
- `ContentRouting::resolve_slug` method with a default `None` implementation.
- `ContentRouting` implementation for `ContentConfigRaw`.
- `extract_slug_from_pattern` helper for URL pattern slug extraction.
- `ContentRouting` blanket impl for `Arc<T>` where `T: ContentRouting`.

### Changed
- `RouteClassifier` accepts an optional `ContentRouting` provider.

## [0.1.9] - 2026-02-05

### Added
- `MarkdownFrontmatter` struct for YAML frontmatter in markdown responses, with builder methods for description, author, published_at, tags, and url.
- `MarkdownResponse` struct combining frontmatter and body.
- `ContentNegotiationConfig` struct for server content negotiation settings.

### Changed
- `ServerConfig` now carries a `content_negotiation` field.

## [0.1.4] - 2026-02-04

### Breaking
- **Breaking:** `JwtAudience` is no longer `Copy` because it now contains a `Resource(String)` variant. Migrate by passing `&JwtAudience` (e.g. to `JwtClaims::has_audience`, whose signature changed accordingly).

### Added
- `capabilities` module with MCP UI extension types.
- `McpExtensionId` enum.
- `McpAppsUiConfig` struct.
- `ToolVisibility` enum with `Model` and `App` variants.
- `McpCspDomains` struct with builder for CSP domain configuration.
- `McpResourceUiMeta` struct for resource UI metadata.
- `JwtAudience::Resource(String)` variant for RFC 8707 resource indicators.
- `WWW-Authenticate` header with `resource_metadata` on all 401 responses for MCP OAuth 2.1 compliance.

### Changed
- `Secrets::get` uses `char::is_uppercase` as a method reference.
- Removed doc comments from `ToolUiConfig` methods per coding standards.

## [0.1.3] - 2026-02-03

### Added
- `ActivityRequest` and `ActivityData` types for cloud activity tracking.
- `ApiPaths::CLOUD_ACTIVITY` endpoint constant.
- `ApiPaths::ACTIVITY_EVENT_LOGIN` and `ApiPaths::ACTIVITY_EVENT_LOGOUT` event-type constants.

### Removed
- `WebhooksConfig` and `UserEventsWebhookConfig` from profile configuration.
- `webhooks` field on `Profile`.

## [0.1.2] - 2026-02-03

### Added
- `AiResponse::with_streaming` builder method marking responses as streaming.

## [0.1.1] - 2026-02-03

### Removed
- **Breaking:** `credentials_path` and `tenants_path` fields on `CloudConfig`, plus `Profile::credentials_path` and `Profile::tenants_path`. Migrate by resolving these paths via `ProjectContext` typed paths.

### Changed
- Secrets and profile loading use explicit `map_or_else` patterns in place of `unwrap_or_default`.

## [0.1.0] - 2026-02-02

### Changed
- First stable release; all workspace crates aligned at 0.1.0.

## [0.0.14] - 2026-01-27

### Added
- `ToolUiConfig` struct for configuring UI metadata on MCP tool definitions.
- `ToolUiConfig::to_meta_json` method emitting UI metadata JSON.

## [0.0.13] - 2026-01-27

### Changed
- `Part` enum match arms use `Self::` instead of the type name for clippy compliance.

## [0.0.11] - 2026-01-26

### Breaking
- **Breaking:** `ToolResponse::to_json` and the `Artifact::to_json_value` trait method now return `Result<JsonValue, serde_json::Error>` instead of returning `Null` on error. Migrate by handling the `Err` arm at call sites.

## [0.0.7] - 2026-01-23

### Breaking
- **Breaking:** `RotateCredentialsResponse` now returns `internal_database_url` and `external_database_url` instead of a single `database_url` field. Migrate by reading the appropriate URL for the caller's access path.

## [0.0.4] - 2026-01-23

### Added
- `tenant_subscription_cancel` API path for subscription cancellation.
- `ExtensionsConfig` struct for profile-based extension enable/disable configuration.
- `extensions` field on `Profile`.
- `is_masked_database_url` helper for detecting masked credentials.

### Fixed
- Schema validation now handles VIEW-based schemas.
- Migration system infrastructure added.

## [0.0.2] - 2026-01-22

### Changed
- Schemas are registered per-domain via the `Extension` trait; centralized loaders in `systemprompt-loader` are gone.

### Fixed
- `include_str!` paths no longer point outside the crate directory, so the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

- Initial release.
