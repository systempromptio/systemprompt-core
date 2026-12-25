# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.90.0] - 2026-12-17

### Added

- `NodeRole::serves_extensions` and `NodeRole::serves_mcp`.
- `Profile::referenced_variables`: the environment variables a profile interpolates.

## [0.89.0] - 2026-12-16

### Breaking

- `ApiKeyPolicyConfig` gains `issuable_purposes` and no longer derives `Copy`. Migrate a struct literal by adding the field and clone where a copy was taken.

### Added

- `security.api_keys.issuable_purposes` in the profile.

## [0.88.0] - 2026-11-30

### Breaking

- `Profile` gains `mcp_events`. Migrate a struct literal with `McpEventsProfile::default()`. A profile file needs no change.

### Added

- `McpEventsProfile` (`heartbeat_secs`, `max_stream_lifetime_secs`, `max_streams_per_user`, `max_streams_per_service_account`), with `MIN_HEARTBEAT_SECS` and `MAX_HEARTBEAT_SECS`.

## [0.86.0] - 2026-11-23

### Added

- The Vertex rate card prices `google/gemini-4-argon` (`vertex-gemini-4-argon`, 4.00 / 20.00 per million, cache read 0.20) and `google/gemini-4-hydrogen` (`vertex-gemini-4-hydrogen`, 1.50 / 7.50, cache read 0.075, `price_until` 2027-01-11), both GA on the gemini wire, so Vertex discovery publishes them where the project lists them.
- The Vertex rate card prices `google/gemini-4-carbon` (`vertex-gemini-4-carbon`, 4.00 / 20.00 per million, cache read 0.20) and `google/gemini-4-neon` (`vertex-gemini-4-neon`, 3.00 / 15.00, cache read 0.15, `price_until` 2027-01-11). Google documents both as available to verified enterprise customers; discovery publishes them only in a project whose publisher listing carries them.

## [0.85.0] - 2026-11-21

### Breaking

- `SecurityConfig` and `Config` gain `ui_session: UiSessionConfig`. Migrate a struct literal by adding `ui_session: UiSessionConfig::default()`.
- `SecurityConfig` and `Config` gain `authorize: AuthorizeConfig`. Migrate a struct literal by adding `authorize: AuthorizeConfig::default()`.

### Added

- `profile::UiSessionConfig` (`security.ui_session`): `access_ttl_secs` (default `300`), `absolute_secs` (default `43200`) and `step_up_max_age_secs` (default `600`), with `step_up_required(auth_time, now)`. Profile validation bounds them to `60`–`3600`, `300`–`2592000` and `60`–`absolute_secs`, and refuses an `access_ttl_secs` above `absolute_secs`.
- `profile::AuthorizeConfig` (`security.authorize`): `silent_native_clients` (default `false`), whether remembered consent lets `/authorize` issue silently to a loopback or private-scheme redirect. A default block is omitted from a written profile and an unknown key is refused.

## [0.84.0] - 2026-11-20

### Added

- Profile validation refuses `ui` in `security.jwt_audiences` and `security.allowed_resource_audiences`.

## [0.81.1] - 2026-11-13

### Fixed

- `services::interpolation::VERBATIM_KEYS` includes `command` and `frontmatter`: a disk hook command and skill frontmatter keep the placeholders their client expands.
- `services::interpolation::CLIENT_EXPANDED_VARIABLES` names the variables a client expands; `interpolate_services_yaml` leaves a placeholder naming one as written in every field.

## [0.81.0] - 2026-11-12

### Breaking

- Services config structs refuse unknown keys, `ai.mcp.auto_discover`, `skills.auto_discover`, `ai.history.log_tool_executions` and the flat MCP timeouts are removed, and a `${VAR}` in a services string is resolved at load. Migrate by deleting the keys and setting MCP limits under `ai.mcp.resilience`.
- A profile `${VAR}` without a default fails when unset, and `env::interpolate` returns `Result<String, UnsetVariable>`. Migrate by writing `${VAR:-}` for optional variables.
- `CredentialKind` gains `Caller` and `GoogleWorkloadIdentity`, `CredentialEntry` and `ResolvedCredential` gain `workload_identity`, `CredentialFacts` gains `presents_own_credential`, and `CatalogError` gains variants. Migrate by adding the match arms and fields.
- `RateLimitsConfig` gains `pre_auth_ip_per_second`. Migrate by setting the field in struct literals.
- `Secrets` gains `signing_key_staged_pem` and `signing_key_previous_keys`, and `Secrets::to_subprocess_env` is replaced by `child_env`. Migrate by passing the explicit grants.

## [0.79.0] - 2026-11-05

### Breaking

- **Breaking:** `BrainRecallProfile.working_set` and the `brain.recall.working_set` key are removed. A profile that still names the key fails to load; migrate by deleting it.

## [0.78.0] - 2026-11-04

### Breaking

- **Breaking:** profile structs gain fields: `BrainRecallProfile.{source_timeout_ms, working_set}`, `BrainCaptureProfile.session` and `BrainProfile.consolidation`. All are optional in YAML. Migrate struct literals by adding them.

### Added

- `brain.recall.source_timeout_ms` (default `40`), bounding each source check during recall.
- `brain.recall.working_set` (default `true`), running the recall tiers over the precomputed working set.
- `BrainSessionCaptureProfile` (`brain.capture.session`: `enabled`, default `false`; `max_chars`, default `4000`) and `BrainCaptureProfile::session_capture_on`.
- `BrainConsolidationProfile` (`brain.consolidation`: `enabled`, default `false`; `daily_token_budget`, falling back to `extraction.daily_token_budget`).
- `services::brain::SYNONYMS_FILE` and `services::estimate_text_tokens`.

### Changed

- `brain.recall.deadline_ms` defaults to `200`.
- `brain.capture.sources` defaults to `[document, comment, entered]`.

### Fixed

- `brain` and `notifications` join `BUNDLE_ALLOWED_DIRS`, so a profile that pins bundle sources composes `services/brain/` and `services/notifications/`.

## [0.77.0] - 2026-11-01

### Breaking

- **Breaking:** `Profile` gains `brain: BrainProfile`. The YAML block is optional and defaulted, and `enabled` defaults to `false`. Migrate struct literals by adding `brain: BrainProfile::default()`.
- **Breaking:** `RateLimitsConfig` gains `brain_per_second` (YAML optional, default `50`), and `per_second_budgets` returns fifteen entries. Migrate struct literals by adding the field or `..RateLimitsConfig::default()`.

### Changed

- `BrainCaptureProfile.sources` accepts `session`, `AutoConfirmPolicy.document` accepts `project_policy` and `BrainExtractionProfile.provider` is accepted; in 0.77 the session pathway captures nothing, `project_policy` behaves as `never` and `provider` is not read.

## [0.76.0] - 2026-10-29

### Breaking

- **Breaking:** `Profile` gains `notifications: NotificationsProfile`. The YAML block is optional and defaulted. Migrate struct literals by adding `notifications: NotificationsProfile::default()`.
- **Breaking:** `RateLimitsConfig` gains `notifications_per_second` (YAML optional, defaulted), and `per_second_budgets` returns fourteen entries. Migrate struct literals by adding the field or `..RateLimitsConfig::default()`.
- **Breaking:** `GatewayConfigSpec` and `GatewayConfig` gain `bridge_instance: Option<BridgeInstanceSpec>`; `BridgeReleasesSpec` gains `min_version`, `max_version` (`Option<semver::Version>`) and `enforce_max: bool`; `BridgePolicyConfig` gains `allow_user_disable: bool`. Every YAML field is optional and defaulted. Migrate struct literals by adding `bridge_instance: None`, `min_version: None, max_version: None, enforce_max: false` and `allow_user_disable: false`.
- **Breaking:** `GatewayProfileError` gains `BridgeInstancePathNotRelative`, `BridgeVersionBuildMetadata`, `BridgeVersionWindowInverted`, `BridgePinnedVersionInvalid` and `BridgePinnedVersionOutsideWindow`. Migrate by adding arms (or a wildcard) to exhaustive matches.

### Added

- The `gateway.bridge_instance` block, the bridge release window (`min_version`, `max_version`, `enforce_max`) and `bridge_policy.allow_user_disable`, validated at load.
- The optional `notifications` profile block and the `notifications` services config plane.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `server.role: admin` is replaced by `api` and `worker`. `api` serves the console, agent, MCP, content, stream, messaging, extension and static routes and runs no scheduler or MCP/agent processes; `worker` runs the scheduler, owns the MCP and agent processes and requires `server.advertise_url`. A profile that names `admin` is refused with an error naming both. `NodeRole::Admin`, `NodeRole::serves_admin` and `NodeRole::runs_workers` are removed; `NodeRole::ALL_ROLES` lists five roles and `NodeRole::from_str` returns `NodeRoleParseError`. Migrate to `NodeRole::{Api, Worker}`, `serves_api`, `runs_scheduler`, `supervises_processes` and `writes_shared_caches`.
- **Breaking:** `database.pool.max_connections_by_role` takes `api` and `worker` instead of `admin`, and `RoleMaxConnections::entries` returns five entries. Migrate by renaming the key.
- **Breaking:** `ServerConfig` and `Config` gain `advertise_url: Option<String>`. Migrate struct literals by adding `advertise_url: None`.
- **Breaking:** `CloudConfig` gains `provider: HostingProvider` (`systemprompt`, `kubernetes`, `gke`, `docker_local`), `deploy: Option<DeployConfig>` and `operator: Option<OperatorAuthConfig>`. Migrate struct literals by adding `provider: HostingProvider::default(), deploy: None, operator: None`.
- **Breaking:** `Profile` gains `licence: LicenceConfig`. Migrate struct literals by adding `licence: LicenceConfig::default()`.
- **Breaking:** `ProfileError` gains `ReadOnly { path, source }`, returned when an overlay write hits a read-only or permission-denied filesystem. Migrate by adding an arm (or a wildcard) to exhaustive matches.
- **Breaking:** a plane the profile does not name under `config_planes.authority` now runs under `db` authority (previously `file`), and a plane whose declaration file is absent is `undeclared` whatever the profile says. Migrate a deployment that relied on the implicit `file` default by naming each such plane `file`.

### Added

- `HostingProvider` with `ALL`, `as_str`, `is_systemprompt`, `is_docker_local`, `is_self_managed`, `is_hosted`, `deployment_host_markers` and `is_deployment_host`; `UnknownHostingProvider` for an unrecognised value; `Profile::hosting_provider` and `Profile::is_deployment_host`.
- `DeployConfig`, `GitOpsConfig` (`digest_key_segments`, `render_commit_message`, `DEFAULT_GITOPS_COMMIT_MESSAGE`) and `OperatorAuthConfig` (`default_operator_scopes`) under `cloud.deploy` and `cloud.operator`, validated for a self-managed provider.
- `LicenceConfig` (`multi_tenant`, `licence_id`, `endpoint`, `interval_secs`, `enabled`, `effective_interval_secs`) and the `LICENCE_SIGNING_SECRET` key; a multi-tenant licence is validated at profile load.
- `NodeRole::shares_process_ownership`, `reads_shared_services_composition` and `is_single_node`.

### Changed

- A profile overlay is written through a staged file in the same directory and renamed into place, so a reader never sees a partial profile.
- The deployment host identity consults `POD_NAME` before `HOSTNAME` and `FLY_MACHINE_ID`.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `OpenCodeMarketplaceConfig::theme` becomes `themes: Vec<_>` plus `default_theme` and `theme_mode`; YAML's single `theme:` form is still read. Migrate by reading `themes` and `default_theme_ref()`.
- **Breaking:** `ServicesBundleManifest::content_hash` and `BundleSourceState::content_hash` are `ContentHash`, and `ServicesBundleManifest::compute_content_hash` returns it. The serialised form is unchanged.
- **Breaking:** `BridgeProfileResponse` gains `model_names`, and its `models` and `model_limits` are keyed by `ModelId`. The wire form is unchanged.
- `ExternalAgentConfig` gains `default_enabled: bool`. YAML without the key is unchanged; migrate struct literals by passing `default_enabled: true`.

### Added

- `external_agents.<host>.default_enabled` and `ServicesConfig::instance_hosts()` (`InstanceHosts`).
- `BUNDLE_ALLOWED_DIRS` includes `documents/` so a composed services root keeps the document template catalog.

### Changed

- `prompt_caching` defaults to on; set `prompt_caching: false` to opt out. `ModelCapabilities::default()` returns it on.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `DiscoveryReport`, `VertexRateCard`, `VertexRateCardEntry`, `VertexRateCardDefect` and `DocumentedLaunchStage` move from `services::providers` to `services::catalog::vertex`; `ChainSelection`, `ScopeChain`, `RouteScopeChains` and `UnmappedScope` are removed with route scope chains; `GatewayProfileError` drops its provider-registry, scope-chain and route pricing variants (`RouteProviderNotInRegistry`, `DefaultProviderNotInRegistry`, `RouteScopeChainsEmpty`, `RouteModelUnpriced` and the rest), which the catalog loader now reports; `BridgeProfileParams` loses `default_model` (see `presented_default_model`). Migrate imports to `services::catalog::vertex`.
- **Breaking:** `bridge_profile::{build_for_user, is_model_servable_for_user, provider_health_for_user}` are removed; `build`, `is_model_servable` and `provider_health` take the `ResolvedCatalog` and the caller's credentials, and `presented_default_model` is new. Migrate by calling the catalog form.
- **Breaking:** the `services::providers` module is removed with `ProviderRegistryResult`, `contains_model` and `is_hidden_model`, and the route helpers `declared_id`, `matches_request`, `all_context_fallbacks` and `context_fallback_views` are removed with the 0.72 route shape. Migrate by resolving through `ResolvedCatalog` and `routing::resolve_route`.
- `Profile::load_layered`, `Profile::load_from_path` and `Profile::from_layers` load `profiles/<env>/profile.yaml` over `profiles/base.yaml` (`merge_yaml`: maps merge, sequences replace). `Profile::from_yaml` layers the overlay text over the base beside it.
- `ServerConfig` gains `external_url` and `extra_cors_origins`; `api_server_url`, `api_internal_url`, `api_external_url`, `use_https`, `cors_allowed_origins`, `SecurityConfig::issuer` and `AuthzHookConfig::url` are `#[serde(skip)]` and filled by `Profile::derive_fields`. Stating one is `ProfileError::DerivedField`. `ServerConfig::new` builds one from host, port and external URL.
- `PathsConfig` gains `root`; every other relative path resolves against it.
- `Profile::save_overlay` / `create_overlay` and `profile::overlay::apply_changes` write edits to the overlay only.
- Removed `ProfileInfo`, `ProfileError::MovedToServices`, `MOVED_SECTIONS` and the `evaluation` alias. Legacy shapes are `ProfileError::LegacyShape` with `MIGRATE_COMMAND`. New `ProfileError::{MissingOverlay, WriteFile, UnparsableExternalUrl, ExternalUrlNotHttp}`.
- `Profile::validate_committed` / `committed_source_errors` refuse absolute temp paths in committed profile layers.
- `GatewayConfigSpec::catalog_route_id`, `GatewayConfig::{catalog_route_id, effective_catalog_route_id}`, `ResolvedCatalog::catalog_route_id` and `ResolvedTarget::access_route_id` are removed; `ResolvedCatalog::route_ids` is the declared routes only and `ResolvedTarget::route` is `None` for a request no route matched.
- `profile::GovernanceConfig` gains `unapplied_planes: UnappliedPlaneMode` (`warn` default, `deny`; serde default) and `Profile::unapplied_plane_mode()`. Migrate struct literals by adding `unapplied_planes: Default::default()`.
- The provider catalog is five objects in four files under `services/ai/`: `credentials.yaml` (`CredentialRegistry`, `CredentialEntry { kind: platform | personal, secret, label }`), `providers.yaml` (`ProviderRegistry` keyed by `ProviderId`, `ProviderConfig` with `credential`, `user_agent`, `forward_headers`, `extra_headers`, `governance`, `enabled`, `capabilities` defaults and `endpoints`), `models.yaml` (`ModelRegistry`, `ModelEntry` with `upstream_model`, capability overrides, `limits`, `pricing`, `governance`, `clients`) and `deployments.yaml` (`DeploymentRegistry`: model → ordered `provider/endpoint` refs or `DeploymentDetail`). `ServicesConfig` gains `credentials`, `models` and `deployments`; `providers` is the new map.
- `ResolvedCatalog` (`services::catalog`) is the one runtime view: `ResolvedCatalog::build(CatalogInput, &CatalogContext)` validates every reference and `resolve(&ModelRequest) -> ResolvedTarget` dispatches `model → deployment → endpoint → provider → credential`. `ServicesConfig::resolve_catalog` builds it; `CatalogDocument` reads and merges catalog files and refuses the pre-0.73 shape with the `config migrate` hint.
- Gateway routes are policy only: required declared `id`, `label`, `models` glob(s), `when.scope`, `deployments` (a narrowing of the model's own), `strategy`, `context_fallbacks` (model ids) and `alias: {requested, model}`. `gateway.default_model` is a `ModelId` and refuses `[1m]`; `gateway.catalog_route_id` addresses requests no route matched (default: the 0.72 `*` route id).
- Deleted: `ProviderEntry`, `ProviderModel`, `ProviderCredentialSource`, `ProviderEntry::credential_from`, `surface_for`, `find_served_model`, `upstream_model_in`, route `chain.rs` (`RouteScopeChains`, `ScopeChain`, `ChainSelection`, `UnmappedScope`, `by_scope`, `fallbacks`), `AiConfig::default_provider`, `AiConfig::providers`, `AiProviderConfig`, `GatewayConfig::{default_provider, allow_unlisted_models, hidden_requires_route, resolve_route, candidate_routes, is_model_exposed, dispatchable_route_ids}`, `GatewayRoute::{model_pattern, provider, upstream_model, extra_headers, pricing, fallbacks, by_scope, weight}`, `SystemPromptRule::model_pattern` (now `models`), `ProviderRegistryError`.
- The settings `ai.providers` carried have new homes: `ProviderConfig.resilience` (provider default) with an optional `EndpointConfig.resilience` override, `ProviderConfig.google_search_enabled` (refused on a provider with no `gemini`-wire endpoint), and `AiConfig.default_image_model` (must be a deployed model with `image_generation`). `ResolvedProvider`/`ResolvedEndpoint`/`ResolvedHop` carry the effective resilience and search flag; `ResolvedCatalog::default_image_model`; `CatalogInput.default_image_model`. `AiConfig` is no longer `Copy`.
- `AiConfig` refuses unknown fields, so a tree that still sets `ai.default_provider` or `ai.providers` fails to load.
- The embedded default catalog is `DefaultCatalog::FILES` (the five files in the new shape); `ProviderRegistry::default_seed` is gone.
- The Vertex rate card moved to `services::catalog::vertex`; entries are keyed by endpoint shape (`wire`) instead of a provider name, `to_model_entry` replaces `to_provider_model`, and its errors are `VertexRateCardError`.
- `bridge_profile` builds from the `ResolvedCatalog` with `CredentialFacts`; `default_model` is presented as `<id>[1m]` only when the model is advertised to Claude clients and its context window is at least 1M.
- `systemprompt::RuntimeBuilder`, `systemprompt_governance::authz::ReconcileReport` and `systemprompt_cli::admin::config::catalog::CatalogCommands` implement `Copy`, so a non-`move` closure captures them by reference. `#[must_use]` is added to `AgentRegistry::new`, `AgentRegistryProviderService::new`, `AgentReconciler::new`, `AgentMonitor::new`, `AgentDatabaseService::new`, `LogActor::platform`, `GatewayConfig::find_route`, `DeploymentService::{load_config, list_enabled_servers}`, `bridge_profile::{provider_health, is_model_servable}` and `route_needs_thought_signatures`. Migrate by using each result, or binding it to `_` where it is discarded on purpose.
- `RETIREMENT_NOTICE_DAYS` moves from `services::providers` to `services::catalog::vertex` (re-exported at `services`). `services::RouteDeployment` is an enum, `Endpoint(EndpointRef)` or `Weighted(WeightedDeployment { endpoint, weight })`, read through `endpoint()` and `weight()`. `RetentionConfig` gains `agent_run_dirs_days`. Migrate by matching the enum or calling its accessors, and adding the field to struct literals that do not spread `..Default::default()`.

### Fixed

- `ResolvedHop::bills_same_credential` compares the catalog credential, so two hops bill the same account exactly when they share one credential.

## [0.72.1] - 2026-10-22

### Breaking

- `ProviderEntry` gains `credential_from: Option<ProviderId>`, so struct literals need the new field (`None` keeps a provider on its own key).

### Added

- `ProviderEntry::credential_owner` names the entry whose personal key a provider uses, and `takes_own_personal_key` is true only for the entry that owns that key. The bridge profile reports a shared entry as configured when its owner's key is stored.

## [0.71.0] - 2026-10-21

### Added

- Providers accept `credential: platform | user`, `user_agent` and `forward_headers`; `ProviderEntry::is_user_credential`, `platform_secret` and `forwards_header`.
- `Secrets::custom_secret` reads a custom secret from the profile's secrets source.

### Changed

- **Breaking:** `ProviderEntry::api_key_secret` is `Option<SecretName>` and `ProviderEntry` gains `credential`, `user_agent` and `forward_headers`.
- **Breaking:** `profile::PlaneAuthority` is re-exported from `systemprompt-provider-contracts`.

## [0.70.0] - 2026-10-18

### Added

- Profile sections `config_planes.authority`, `server.shutdown`, `observability.log_format`, `secrets.refresh_secs`, `security.api_keys.max_lifetime_days`, `database.pool.max_connections_by_role`/`session_max_connections`, `paths.data`, `storage.backend: s3`, `governance.quota.shared_subject_shards` and `scheduler.unlisted_jobs`.
- `database_session_url` secret.

### Changed

- **Breaking:** `security.allow_registration` and `security.allow_dynamic_client_registration` default to `false`.
- **Breaking:** `storage.shared: true` requires `paths.data`; an S3 bucket name containing `_` or `.` requires `path_style: true`.
- **Breaking:** gateway `hidden_requires_route` defaults to `true`.

## [0.69.0] - 2026-10-15

### Changed

- `ServicesConfig::instance_enabled_hosts` owns the instance-enabled bridge host rule.

## [0.67.0] - 2026-10-13

### Added

- `profile.secrets.source: external` and `profile.secrets.external: { kind, refresh_secs, <provider config> }` (`ExternalSecretsConfig`); `SecretsConfig::external` and `SecretsSource::External`, with `SecretsSource::source_name` for messages.

### Changed

- `BUNDLE_ALLOWED_DIRS` includes `workflows/`, so a composed services root keeps every bundle's workflow definitions.

## [0.66.0] - 2026-10-13

### Added

- `AgentMetadataConfig::agent_run` (`agentRun`, alias `agent_run`) and `DiskAgentConfig::agent_run`: an optional agent-runs `RunRequest` template, opaque JSON here. When set, the agent's A2A server queues each message as a headless agent run. Defaults to none.
- `NodeRole::Runner` and `NodeRole::runs_runner_services()`, true for `All` and `Runner`: a single-node deployment starts the extensions' runner services; a runner node starts only them.

### Breaking

- `NodeRole` gains `Runner`; exhaustive matches must handle it.

## [0.65.0] - 2026-10-09

### Added

- `database.pool.statement_cache_capacity` (default 100, validated 0..=1000) sets sqlx's per-connection prepared-statement cache. 0 is still accepted but leaks.

### Fixed

- A marketplace manifest writes `default_included` and `source` only when its `access:` block declares something (`MarketplaceAccess::is_declared`); an absent block leaves an existing row as the access-control plane set it.

### Breaking

- The profile `PoolConfig` gains `statement_cache_capacity: Option<usize>`; a struct literal must name it or use `..Default::default()`.

## [0.64.0] - 2026-10-08

### Added

- `retention.archived_users_days` (default 90): how long an archived user stays restorable before `database_cleanup` purges it.

## [0.63.1] - 2026-10-08

### Fixed

- `config::stable_instance_id` falls back to `FLY_MACHINE_ID` when `HOSTNAME` is absent or blank; Fly does not export `HOSTNAME` to application processes.

## [0.63.0] - 2026-10-07

### Added

- First release. The services manifest (`services`), startup validators (`validators`), on-disk profile (`profile`), global `Config` (`config`), secrets document (`secrets`), path constants (`paths`) and `${VAR}` interpolation (`env`) move here from `systemprompt-models`, with the `/v1/bridge/profile` builder (`bridge_profile`, formerly `systemprompt_models::bridge::profile::{build, BridgeProfileParams, provider_health, is_model_servable}`) and `McpDeploymentProvider` (formerly `systemprompt_models::mcp`). The root re-exports (`Config`, `Profile`, `Secrets`, `ServicesConfig`, `AgentConfig`, `PluginConfig`, `SkillsConfig`, `interpolate`, `split_frontmatter`, …) keep their names. Migrate by depending on `systemprompt-manifest` and renaming `systemprompt_models::{services, validators, profile, config, paths, env, secrets}` to `systemprompt_manifest::…`.
- `services::providers::surface_for(protocol)` replaces `WireProtocol::surface`.
- `ServerConfig` and `Config` gain `role: NodeRole` (`profile::NodeRole`: `all` | `gateway` | `admin`, default `all`) and `max_in_flight: Option<NonZeroU32>` (`0` rejected at parse); a struct literal must name them (`NodeRole::All` / `None` keep the old behaviour).
- `ProfileDatabaseConfig` gains `migrate_on_boot` (default `true`); a struct literal must name it.
- `StorageConfig` gains `bucket`, `prefix`, `public_read` and `credentials` and is no longer `Copy`; `StorageBackend` gains `Gcs`. Profile validation checks the bucket name and prefix, refuses `storage.shared` with `gcs` and the GCS keys with `local`. A struct literal must name the new fields (`..StorageConfig::default()`), and an exhaustive `match` on `StorageBackend` needs a `Gcs` arm.
- `GatewayConfig` gains `require_scopes: Vec<ScopeDimension>`.
- Path constants `EXPORTS`, `DATA` and `SCRATCH` (`data/scratch`) for the writable storage roots.

### Breaking

Relative to the same types in `systemprompt-models` 0.62:

- `gateway.routes[].fallback_provider` and `fallback_upstream_model` are removed; a route lists `fallbacks: [{provider, upstream_model}]` in the order they are tried, and an old key is refused at load with `unknown field`. `GatewayRoute` gains `fallbacks: Vec<RouteDeployment>` and `by_scope: Option<RouteScopeChains>`; `GatewayRoute::fallback_view` is replaced by `chain_for`, `chain_views`, `deployment_views` and `all_chains`, and `GatewayProfileError::{RouteFallbackProviderNotInRegistry, RouteFallbackIsPrimary, RouteFallbackModelWithoutProvider}` by `RouteDeploymentProviderNotInRegistry`, `RouteScopeChainProviderNotInRegistry`, `RouteDeploymentDuplicate`, `RouteScopeChainsEmpty` and `RouteScopeKeyEmpty`. Migrate `fallback_provider: x` / `fallback_upstream_model: m` to `fallbacks: [{provider: x, upstream_model: m}]`.
- `GatewayRoute.id` is `Option<RouteId>` (no empty-string sentinel); read it through `effective_id()`, and the loader backfills with `ensure_id()`.
- `ModelConfig.id` and `ModelConfig::new` use `ModelId`; `GatewayProfileError::DuplicateRouteId.id` is `RouteId`; `ProviderRegistryError::DuplicateModel.id` is `ModelId`, `EmptyModelId` carries `provider: ProviderId` and `InvalidVertexRateCard` is `{ entry: ModelId, defect: VertexRateCardDefect }`.
- `ExtensionsConfig.disabled` is `Vec<ExtensionId>`, `is_disabled` takes `&ExtensionId` and `JobConfig.extension` is `Option<ExtensionId>`.
- `TeamsAppConfig.app_id` is `TeamsAppId` and an empty `app_id` is rejected.
- `McpDeploymentProvider` is a native async trait and its `Dyn*` alias is removed.
- Every services `validate()` returns `systemprompt_models::errors::ServicesValidationError` (formerly `ConfigValidationError`), and secrets loading fails with the typed `systemprompt_models::errors::SecretsError` (`Parse { context, source }`, `PepperTooShort { min, actual }`).
- `services::skill_frontmatter::{PLATFORM_OWNED_SKILL_KEYS, is_platform_owned_skill_key, render_passthrough_frontmatter}` are `systemprompt_models::bridge::manifest::skill_frontmatter::*`; the parse, split and check helpers stay here.
- `DiskHookConfig` gains `timeout: Option<u32>` and its `id` is `Option<HookId>` (a blank id falls back to the directory name); `DiskSkillConfig` gains `frontmatter: Option<serde_yaml::Mapping>`, its id is `Option<SkillId>` resolved by `resolved_id`, and an unknown host in its `hosts` list is a validation error. `MarketplaceConfig` gains `external_plugins: Vec<ExternalPluginEntry>` and `claude_code: Option<ClaudeCodeMarketplaceConfig>`, and `ExternalMarketplaceSource::{Github, Git}` gain `reference: Option<String>` (serialised as `ref`). A struct literal must name the new fields (`None` / `vec![]` keep the old behaviour).
- `services::registry::{ServiceModule, ServiceStatus}` type the services registry (the agent and MCP status duplicates collapse onto them).
- `Profile::from_env` and the `MissingEnvVar`/`InvalidEnvVar` variants only it produced are removed.
- Cloud profiles reject `server.instance_id`; the replica identity comes from `HOSTNAME`. Migrate by deleting the key from cloud profiles.

### Fixed

- A conditional provider route is validated against the model its provider serves (id, alias or upstream name), and every deployment of every chain is priced and governance-checked at load.
