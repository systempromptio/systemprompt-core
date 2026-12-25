# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Added

- `admin users api-key issue --purpose`.

### Changed

- New installs and every key rotation generate an Ed25519 token key; TLS runs on `aws-lc-rs` with hybrid `X25519MLKEM768` preferred.

### Security

- `infra services stop`, `restart api`, `cleanup` and `serve` signal an API server only when its marker names this installation's root.

## [0.88.0] - 2026-11-30

### Changed

- A profile written by `admin setup` and the cloud profile builders carries the default `mcp_events` block.

## [0.87.0] - 2026-11-24

### Breaking

- `BundleArgs` gains `requires_core: Option<String>` and `ActiveReport` gains `held_back: Option<String>`. Migrate a struct literal by setting them to `None`.
- `services refresh` exits 1 when a source was held back or the composition fell back, including when other sources changed. Migrate a supervisor that restarts on `3` by reading the printed table of changed sources on exit 1.

### Added

- `services bundle --requires-core <range>`; `services inspect --active` and `cloud doctor` report held-back sources.

## [0.86.0] - 2026-11-23

### Breaking

- `shared::disk_logs` is removed; its helpers are `systemprompt_models::path_confine::logs`. Migrate by importing from there.

### Fixed

- `admin agents logs` and `plugins mcp logs` read only beneath the profile's logs root: `--logs-dir` must lie inside it, names must be one path segment, links resolving outside are refused, and `plugins mcp logs` no longer falls back to `/var/log`.
- `infra services stop`, `restart` and `cleanup` wait for the process to exit against the profile's shutdown deadlines before SIGKILL.

## [0.85.0] - 2026-11-21

### Changed

- `admin setup` profiles set `security.ui_session` to its defaults, which a written profile omits.
- `admin setup` profiles set `security.authorize` to its defaults, which a written profile omits.

## [0.82.0] - 2026-11-16

### Added

- `run_with(BuildIdentity)` lets an embedding binary name itself.

### Fixed

- `admin config catalog discovery` runs the read-only Vertex discovery pass itself and reports its outcome.

## [0.81.0] - 2026-11-12

### Breaking

- Irreversible commands exit non-zero in non-interactive use without `--yes`, and Ctrl-C exits 130. Migrate by passing `--yes` in scripts.
- `SystemCommandRunner::new`, `DockerCli::new` and `DeployOrchestrator::new` take the foreground child registry, `SetupArgs` and the command enums gain fields and variants, and the setup and tenant helpers change arity. Migrate by passing `foreground_children()` and adding the match arms.
- `core::files::delete::execute_with_pool` takes the `FileStorage`. Migrate by passing `file_storage()`.

### Added

- `admin keys stage|promote|rotate`, `admin config secret migrate-git-credentials`, `admin users federated-rekey`, `admin bridge signing-key-fingerprint`, `admin config credential add --kind caller`, `admin setup --vertex-project` and `--vertex-key-file`, `infra db migrate --full`, and `plugins seams`.

### Fixed

- `admin config validate` reports a services failure as a result with a non-zero exit, and `mcp call` fails on an embedded resource it cannot render.

## [0.78.0] - 2026-11-04

### Fixed

- `infra jobs run` exits non-zero when a job fails, whether its execution errored or it reported failure. It prints the per-job table, then names each failed job and its error. With `--all` it fails when any job failed.

## [0.77.0] - 2026-11-01

### Added

- Cargo features `notifications`, `brain`, `collab`, `engine-loro`, `office` and `full` (all of them), mirroring the facade's optional domains; the bare binary is the core runtime alone.
- `admin::issues::triage_as` (`triage::execute_as`): `admin issues triage` runs through it with the triager's user id; `execute` resolves it from the CLI session.
- Rate-limit presets carry `brain_per_second`.

### Fixed

- `admin issues show` and `admin issues triage` refuse a malformed report id before querying.
- `cloud dockerfile` renders for the active profile, carrying `SYSTEMPROMPT_PROFILE` and its `cloud.image`.

## [0.76.0] - 2026-10-29

### Added

- `systemprompt admin issues list|show|triage`.
- `admin bridge list` shows each session's release version and state.

### Changed

- `admin config rate-limits` covers `notifications_per_second`.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `TenantSummary` and `TenantDetailOutput` replace `tenant_type: String` with `provider: HostingProvider`; `DeployRequest` gains `licence_secret_required`; `DeployEvent` gains `SecretsExternal`, `RolloutCommitted`, `ReadinessWaitStarted` and `TenantReady`; `CloudCommands::Deploy` gains `wait`; and `CloudCommands` gains `Fleet`, `TenantCommands` gains `Add` and `AdminCommands` gains `Licence`. Migrate struct literals and add arms (or a wildcard) to exhaustive matches.
- **Breaking:** `DeployOrchestrator::deploy` takes the `DeployProvider` as its first argument, `DeployRequest::credentials` is replaced by `platform_credentials: Option<CloudCredentials>`, `DeployOptions` gains `wait_ready`, and `AuthCommands` is no longer `Copy` (`Login` gains `issuer` and `client_id`).
- **Breaking:** `ExecutionTarget` gains `SelfManaged { hostname }`; `routing::authorize_target` exchanges it for a `Remote` target.

### Added

- `cloud deploy` to `kubernetes` and `gke` through GitOps, `cloud tenant add`/`delete` for self-managed tenants, `cloud auth login --issuer --client-id`, `cloud fleet run`, `cloud doctor --distributed` and `admin licence status`.
- `cloud doctor` fails on a database holding migrations newer than the binary.

### Changed

- A cloud profile with no `cloud.tenant_id` runs routed commands locally; the deploy preflight is its own step.

## [0.74.0] - 2026-10-27

### Breaking

- `admin config planes`' `ApplyArgs` gains `dry_run: bool`. Migrate struct literals by passing `dry_run: false`.

### Added

- `admin config planes apply --dry-run` reports what an apply would change without writing or auditing.
- `core services validate` reports an `agents_md` finding that warns when the tree's `OpenCode` rules render to more than 24,000 characters.

## [0.73.0] - 2026-10-25

### Breaking

- **Fixed:** `admin config migrate [--check] --services <dir> --database-url <url>` runs: the admin dispatcher's database-scoped gate now lets `config migrate` through instead of refusing it with "requires full profile context".
- **Breaking:** the `admin config provider` (`ProviderCommands`, `EnableArgs`, `DisableArgs`) and `gateway default-provider` (`DefaultProviderCommands`) command types, their outputs (`ProviderInfo`, `ProviderListOutput`, `ProviderSetOutput`) and `admin::setup::catalog::{build_registry, build_routes}` are removed with the 0.72 catalog editor.
- `cloud doctor`'s `services-source` check reads the cache's `state.json` and degraded record instead of the process provenance.
- `core services refresh` reports `Changed` and retries when the composed hash was never reconciled (`outcome_with_pending`); `cloud doctor` gains a `services-source` check.
- `config apply` honours `--database-url` through `CommandContext::with_database_url_override`; `config migrate --database-url` requires `--services`.
- `admin config` setters load the layered profile and write only changed keys to the overlay. `admin config server set --external-url` replaces `--use-https`/`--api-server-url`/`--api-internal-url`/`--api-external-url`; `admin config server cors add/remove` edits `server.extra_cors_origins`; `admin config governance set` drops `--url`. `cloud profile edit` prompts for the external URL only. `admin config validate --profile` also runs the committed-profile temp-path gate.
- `config migrate` rewrites `hooks.evaluation` to `hooks.judge` in `plugins/*/config.yaml` (`migrate::hooks`); with `--services` it runs under `--database-url` (`--data` uses the command context's database).
- `config migrate` writes `route_models` (not `routes`) to `legacy_map.yaml` and no longer writes `gateway.catalog_route_id`; `--data` moves the access rules of a routing-only route and of the catalog route onto their `model/<glob>` entity (`DataReport::route_rules_moved_to_models`). `services refresh` reports `registered` and `deleted` gateway routes only; marketplace access is applied by `config apply`.
- `admin config planes list` adds an `applied` column and titles the table NOT APPLIED with the `unapplied_planes` mode while any plane was never applied; `cloud doctor` adds a `config-planes` check reporting the mode and whether `governance`, `gateway_policies` and `access_control` are applied.
- `admin config migrate` folds `access-control/roles.yaml` into `rules.yaml`, and `--data` moves access rules from legacy route ids to declared ones; `admin access-control export-yaml` renders `rules.yaml`.
- `systemprompt admin config apply` is the deploy pipeline's explicit code-to-database step (three-way merge per entity; conflicts exit non-zero), and `systemprompt cloud sync export` writes the console's database changes as declaration files. Boot applies nothing.
- `systemprompt admin config migrate [--check] [--data] [--services <dir>]` rewrites a pre-0.73 services tree to the catalog shape (replaying 0.72.1 dispatch into deployments), refuses undecidable shapes naming file and keys, writes only after the result loads, emits `services/ai/legacy_map.yaml`, and with `--data` moves personal keys, `ai_requests.credential`/`endpoint` and host-filter tags through it.
- `admin config credential|provider|endpoint|model|deployment` edit the catalog per object; `admin config provider` (the `ai.providers` editor) is replaced, `admin config catalog` keeps only `discovery`, and `admin config gateway` edits `default-model` and declared policy routes (`default-provider` is deleted). `services_io::{CatalogLocation, commit_catalog, write_gateway}` replace `ProvidersFile`, `GatewayFile`, `append_include` and `merged_registry_after_edit`; `config_section::{PROVIDERS,GATEWAY}_INCLUDE_RELATIVE` are deleted.
- `admin setup` and `cloud init`/`cloud profile create` write the catalog files (`admin::setup::catalog::{seed_document, SeedRequest, first_model_on}`, `cloud::init::templates::catalog_files`); `admin::setup::ai_config` and `templates::ai_config(provider)` are deleted (`ai_config()` writes the AI policy only).
- `systemprompt::RuntimeBuilder`, `systemprompt_governance::authz::ReconcileReport` and `systemprompt_cli::admin::config::catalog::CatalogCommands` implement `Copy`, so a non-`move` closure captures them by reference. `#[must_use]` is added to `AgentRegistry::new`, `AgentRegistryProviderService::new`, `AgentReconciler::new`, `AgentMonitor::new`, `AgentDatabaseService::new`, `LogActor::platform`, `GatewayConfig::find_route`, `DeploymentService::{load_config, list_enabled_servers}`, `bridge_profile::{provider_health, is_model_servable}` and `route_needs_thought_signatures`. Migrate by using each result, or binding it to `_` where it is discarded on purpose.
- command functions take the boot or command context instead of reading process state: `admin::agents::logs_db::execute_db_mode_with_pool` and `plugins::mcp::logs_db::execute_db_mode_with_pool` take `&ServicesConfig`; `ConfigSection::{file_path, all_files}` take the `&LoadedProfile` (`file_path` no longer returns a `Result`); `plane_validate::{append_full_validation, plane_declaration_results}` take the `&Config`; `secret_check::run`, `core::services::{inspect, publish}::execute` and `core::content::delete_source::execute` take the `&CommandContext`; `validate::unlisted_jobs_message`, `infrastructure::services::load_service_configs`, `web::paths::WebPaths::resolve`, `web::assets::execute` and `web::templates::execute` take the `&BootContext`; `web::sitemap::execute` and `web::content_types::execute` take the `&Profile`; `admin::session::login::login_for_profile(boot, args)` replaces the profile, path and secrets arguments; `cloud::tenant::resolve_tenant_id` takes an `Option<&Profile>`. Migrate by passing the `CommandContext` or its `boot()`.
- `admin config server set` `SetArgs` replaces `url`, `api_server_url`, `api_external_url`, `api_internal_url` and `use_https` with `external_url`, and `ServerConfigOutput` gains `external_url`; `admin config security set` `SetArgs` drops `jwt_issuer` and `admin config governance set` `SetArgs` drops the webhook `url`, both derived from the profile. `RouteAddArgs` replaces `model_pattern`, `provider` and `upstream_model` with `id`, `label`, `models`, `deployments` and `alias`, and `RouteCommands::Remove` takes `id` in place of `model_pattern`. `ReconcileRow` is `{ bundle, registered, deleted }`, `ValidationSources.registry` is `catalog: &ResolvedCatalog`, `config_section::{PROVIDERS_INCLUDE_RELATIVE, GATEWAY_INCLUDE_RELATIVE}` and the `admin config provider` `ListArgs`/`SetArgs` are removed. `ConfigCommands` gains `Credential`, `Endpoint`, `Deployment`, `Migrate` and `Apply`, `GatewayCommands::DefaultProvider` is `DefaultModel`, `CloudCommands` gains `Sync`, and `CatalogCommands` keeps only `Discovery`; exhaustive matches need an arm. Migrate by building the new argument types and dispatching the new variants.

## [0.71.0] - 2026-10-21

### Added

- `admin config planes export --plane <p> [--out <file>]`, `apply --entity` and `apply --mode seed-if-empty`; `planes::run` executes against a supplied `AppContext`.
- `infra logs request list` shows a billing column and takes `--billing-source platform|user_key`; `analytics costs breakdown --by billing-source` splits platform from member spend.

### Fixed

- `admin users restore` and `admin users legal-hold` resolve archived accounts by id, email or name.

## [0.70.0] - 2026-10-18

### Added

- `admin config planes list|diff|apply --reason` and offline plane validation in `admin config validate`; `--strict` fails when a registered job has no `scheduler.jobs` entry.
- `admin users api-key issue --if-absent [--renew-before-days N] [--secret-file PATH]` and `admin users service-account create`.
- `infra jobs run` takes the scheduler's per-job lock for cluster jobs, with `--lock-wait-secs`.
- `infra db migrate-plan --require-rolling-safe` fails a batch that contains a `@compat: breaking` migration.

### Changed

- Generated profiles set `allow_registration` and `allow_dynamic_client_registration` to `false`.

### Fixed

- `admin users api-key issue --secret-file` revokes the new key when the secret file cannot be written.

## [0.67.0] - 2026-10-13

### Changed

- `admin config secret set` refuses a profile whose secrets come from Vault or an external source: the file it would edit is ignored at boot, so the edit would silently do nothing. Rotate the secret at its source and run `admin config secret check`.
- `admin config secret check` builds the external provider for `secrets.source: external` and reports its `kind`, and the store's `generation`, `last_reload_at` and `last_error`.

## [0.66.0] - 2026-10-13

### Added

- `admin agents run` hands the agent's A2A server the agent-runs launcher (`AgentRunsExtension::launcher`), so an agent with `metadata.agent_run` queues its messages as headless runs. The crate now depends on `systemprompt-agent-runs`.

## [0.65.1] - 2026-10-09

### Added

- `cloud::doctor::profile_checks` runs every doctor check that needs only the profile; `cloud doctor` and the deploy preflight both call it.

### Changed

- `cloud doctor` runs `instance-id` and `trusted-proxies` on every run, not only under `--distributed`. `trusted-proxies` warns on an empty list for a local profile instead of failing, and `proxy-topology` warns instead of failing when a cloud profile's `trusted_proxies` misses `fc00::/7`; profile validation accepts both profiles.

## [0.65.0] - 2026-10-09

### Changed

- `admin setup` and the cloud profile authoring keep writing `governance.authz.hook.mode: webhook` with the loopback url; a registered extension hook under that mode is now used instead of refusing boot.

### Fixed

- `infra db migrate` calls `systemprompt_database::mark_schema_changed`, so pooled connections opened before the migration are recycled on their next acquire.

## [0.64.0] - 2026-10-08

### Changed

- `admin users delete --yes` archives the user (restorable) instead of deleting them; `--reason` and `--legal-hold` are recorded on the archive, and `--purge` physically deletes an already-archived user not under hold. New `admin users restore <user>` and `admin users legal-hold <user> [--release]`.

## [0.63.1] - 2026-10-08

### Fixed

- `cloud doctor`'s `instance-id` check passes a cloud profile without `server.instance_id` and fails one that sets it, matching profile validation; 0.63.0 failed the unset case, so no Fly deploy could pass preflight.

## [0.63.0] - 2026-10-07

### Breaking

- `admin::agents::delete::stop_agent_process` and `stop_verified_port_holder` move to `admin::agents::process_stop` and are async; `infrastructure::services::cleanup::{dry_run_result, log_service_state}` are async.
- `ServicesCommands::Serve` gains `skip_migrate`, and `infrastructure::services::serve::execute` takes a `ServeFlags`.
- The `session` store functions take `&ResolvedPaths` first; `core plugins show` takes a `PluginId`, `api-key revoke --id` an `ApiKeyId`, and `infra db` extension arguments and `plugins config --id` an `ExtensionId` (an empty value is a usage error).
- `--profile` on `cloud doctor`, `cloud deploy` and `cloud backup` accepts only a profile name, not a path.
- The alias `SkillDetailOutput` is removed; use `systemprompt_models::services::SkillDetail`.

### Added

- `infra services serve --skip-migrate` (and profile `database.migrate_on_boot`): the node verifies schema currency and refuses to boot when behind, naming the `infra db migrate --profile <name>` command.
- `admin users api-key issue` takes `--model` (repeatable), `--budget-microdollars`, `--max-requests`, `--window-seconds` and `--scope <dimension>=<value>` (repeatable); `issue` and `list` print limits and scopes.
- `infra services serve` prints the node's `server.role`.

### Changed

- `infra services stop --api`, `restart api` and `cleanup` signal a process on the API port only when it carries the API server marker; `serve` re-executes itself once on Linux and macOS to carry it. `--kill-port-process` asks for interactive confirmation naming the PID for an unverified holder and is refused non-interactively. Port 0 is never inspected.
- Setup and error hints name `systemprompt` subcommands instead of `just` recipes.
- The generated Dockerfile creates `storage/files`, `exports`, `data` and `data/scratch`.
- `admin users merge` builds the owner-reassignment set through the runtime.
- The unreachable `admin config get` and `set` modules are deleted.

### Fixed

- The session store resolves under an injected project root, so tests no longer touch the real `~/.systemprompt`.
- A subcommand `--profile` no longer panics on the global flag.
- Cloud commands fail closed, pass remote argv faithfully and return honest exit codes.

## [0.62.0] - 2026-09-25

### Added

- `admin setup`, `admin identity generate` and cloud profile templates mint `encryption_master_key`; `admin setup` validates it.

## [0.61.0] - 2026-09-24

### Added

- `infra db migrate --repair-drift` re-applies drifted migrations and retries once when the install fails on checksum drift, and only then; it conflicts with `--allow-checksum-drift`.

### Changed

- `infra db migrate` failures carry a classified hint: checksum drift, dangling trigger routine, statement timeout or lock timeout.

## [0.60.0] - 2026-09-23

### Breaking

- **Breaking:** `systemprompt analytics projection {status,sync,rebuild}` is removed, and the other `analytics` commands no longer refuse to run before a reporting baseline exists: they read views over the source tables and are current as of each query.

## [0.59.0] - 2026-09-22

### Added

- `infra db doctor` audits schema residue — live tables no loaded extension declares, and migration ledgers of extensions that no longer exist — and exits non-zero when it finds any. Residue is the schema a deleted crate left behind and the signal that a drop migration is due; boot runs the same audit as a warning.

### Changed

- The tool leaderboards, overview and activity series exclude host-native pseudo-servers (`tool_call_ledger.is_builtin`) wherever "tools" or "servers" is meant; a `Bash` or `AskUserQuestion` call is recorded under the vantage point's own name and is not an MCP server.
- `infra db indexes --table users` output no longer names `idx_users_email`, which the prefix-duplicate prune removed.
- `--model` help names a current catalog model.

## [0.57.0] - 2026-09-19

### Changed

- Governance warning reports retain typed user IDs while grouping and counting users; displayed keys and counts are unchanged.

## [0.56.0] - 2026-09-18

### Fixed

- `plugins mcp call|tools`, `admin agents tools` and `shared::mcp_tools::list_tools_{unauthenticated,authenticated}` send `tools/list` with `params: {}` instead of the `"params": null` rmcp emits for `None`; a strict server (Google's Discovery Engine MCP) refused the latter with `-32602`.

### Changed

- `admin config gateway route add` and `admin setup` build `GatewayRoute` with `name: None`, `description: None`.

## [0.55.0] - 2026-09-17

### Added

- `admin users delete --dry-run` reports the per-table purge counts without deleting.
- `infra db tables` labels planner estimates and gains `--exact` (`COUNT(*)` every table); `infra db query` renders `regclass`, `"char"` and `oid` columns instead of blank cells.
- `infra logs request list` / `audit` print the upstream `finish_reason`.

### Changed

- `plugins mcp call|tools` and `admin agents tools` reach an `external` server by its direct URL (`shared::mcp_tools::direct_url`) instead of a loopback port; `mcp list` / `status` omit the port line for an external server.

## [0.54.0] - 2026-09-16

### Removed

- **Breaking:** `admin evals` (`promote`) is removed.

### Added

- `infra logs request list` shows the `attestation` column; `infra logs request show` prints `client` as `<kind> (<attestation>)` and the recorded `client_evidence`.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `plugins capabilities llm-providers` and the LLM-provider counters in `plugins list|show` are removed with the unimplemented `LlmProvider` seam.
- **Breaking:** `infra logs audit` no longer includes messages or tool calls unless asked (`--messages` / `--tools`).

### Added

- `admin evals promote` samples through the AI request trace seam (`SamplerService::new(Arc<AiRequestRepository>)`).
- `admin config rate-limits` reads, sets, diffs, resets and validates `gateway_per_second`.
- `runner::profile_routing::{BootstrapOutcome, RoutingDecision, decide_routing}` expose the routing decision the runner acts on.
- `analytics projection status|sync --limit <n>|rebuild`; every other `analytics` report command refuses an uninitialised reporting baseline with a rebuild instruction instead of returning empty reports.
- `infra logs request list --until <time>` / `--before <cursor>` (keyset on `(created_at, id)`; each JSON row carries `cursor`); `infra logs audit` is counts-only by default with `--messages` / `--tools`, `--offset` / `--limit` and `--max-content <chars>`; `analytics costs breakdown --by user`, `analytics requests list --user <id> --offset <n>`, `analytics conversations list --source agent|gateway|all --user <id>`. A malformed `--before` cursor is a usage error naming the reason; a negative `infra logs audit --offset` / `--limit`, a non-positive `analytics conversations list --limit` and a negative `analytics requests list --offset` are refused at parse time.

### Changed

- `infra db migrate` fails, after committing everything else, when a declared foreign key could not be created on an established database, naming each key and its cause.
- `infra logs` commands read trace data through `systemprompt_runtime::trace`.
- `admin session login` refuses to proceed on a corrupt session index (`SessionStoreCorrupted`, with the repair hint) instead of silently starting from an empty store; `admin session switch` remains the documented repair path and `show`/`list` render an unreadable store as empty with a warning.
- `infra migrations history` prints `unstamped` for a migration recorded without a checksum; `infra jobs cleanup-logs` runs on `LoggingRepository`.
- `infra db migrate*`, `admin bootstrap`, `admin config reconcile` and session creation connect through `Database::connect`; the profile `database_type` string is no longer consulted.
- `admin evals promote` samples the request through the AI request trace seam; `skills list` pages managed resources by `has_more`.
- `infra logs delete` and `infra logs cleanup` are classed as mutating: they refuse an implicitly selected cloud profile and never fall back to a local run when remote routing fails.
- `admin config validate` fails when a section directory cannot be enumerated instead of silently omitting the section and reporting success.
- `cloud init` and `cloud profile` scaffolding fail when the embedded provider catalog is unreadable instead of writing empty default models; `admin config catalog discovery` fails when the embedded Vertex rate card is unreadable.
- `admin agents validate` fails when secrets are not initialised instead of reporting every provider key as missing.
- `cloud profile show` prints a warning when the profile or services config cannot be loaded; a failed container cleanup after a failed `cloud tenant create` start is reported.
- `core files upload --context` and `core artifacts list --context` validate the id and report an error instead of aborting the process on a malformed value.
- `core services refresh` requires the secrets store up front and fails before contacting any source when it is unavailable, instead of resolving every credential to `None`.

### Fixed

- A command routed to a remote tenant runs exactly once; the runner no longer dispatches it a second time locally after the remote run succeeds.
- `admin config catalog|gateway` leave `services/config/config.yaml` untouched and report the error when the file cannot be read (permissions, a directory, invalid UTF-8) instead of overwriting it with a bare `includes:` block.
- `admin agents run` drains pending streaming audit writes after the A2A server stops.
- `--json` / `--yaml` (and `SYSTEMPROMPT_OUTPUT_FORMAT`) emit the artifact for a command whose result was flagged terminal-skip — every empty-result path — instead of printing nothing; `skip_render` suppresses terminal rendering only. `admin config validate --schema`, `admin session login --token-only` and `admin keys issue --token-only` return their payload as the text artifact, so `--json` carries one document and the terminal output is unchanged.

## [0.52.0] - 2026-09-14

### Changed

- `core skills list|show` overlay published managed skills on the disk catalogue and hide a managed key that is withheld; a managed skill reports `managed://<id>@<bundle digest>` as its path. Without an application context the commands list disk skills and warn.
- The implicit-cloud refusal names `SYSTEMPROMPT_PROFILE` as an explicit selection alongside `--profile`.

### Removed

- `cloud profile show` (`--json`/`--yaml`, `env` filter) no longer reports `systemprompt.env` and `systemprompt.verbosity`; both were derived from environment variables that are no longer read. The profile's `runtime.environment` and `runtime.log_level` are the source of truth.
- `admin evals run`, `replay`, `list` and `show`. Paid evaluation runs only through supervised experiments; `admin evals promote` remains.

### Fixed

- An explicit `--profile <name>` (or `SYSTEMPROMPT_PROFILE`) no longer rewrites the active session. Minting a session for the override used to call `set_active_with_profile`, so `just deploy-check --profile production` left `.systemprompt/sessions/index.json` pointing at production and the next bare `infra db migrate` targeted it. The resolver now carries a `ProfileSource` (`Cli`, `Env`, `Session`, `Discovery`); the session is stored under its key for reuse, and only a session-sourced profile — plus `admin session switch|login`, unchanged — moves `active_key`. Operators who relied on `--profile` to switch the active profile must run `admin session switch <name>`.
- `infra db migrate`, `migrate-down`, `migrate-repair`, `migrate-mark-applied`, `execute`, `assign-admin` and `infra jobs run` refuse a cloud profile that was selected implicitly (stored session or directory discovery): `profile \`<name>\` is a cloud profile selected implicitly (stored session or directory discovery); pass \`--profile <name>\` or set SYSTEMPROMPT_PROFILE to target it`. `SYSTEMPROMPT_PROFILE` counts as explicit because cloud and subprocess boots select their profile through it. `CommandDescriptor::with_explicit_cloud_profile` / `requires_explicit_cloud_profile` mark the commands; the check runs in the runner before routing, so it cannot be bypassed by `external_db_access`. Local profiles are unaffected.

## [0.51.0] - 2026-09-11

### Added

- `admin config catalog discovery` prints the last Vertex discovery report: one row per model with `upstream_or_id`, `state` (`served`, `unpriced`, `priced-not-published`, `explicit`, `retiring`) and the rate card's `retires_on`, followed by `ran_at` and any failed publishers as notes. It reads the daily job's report first and falls back to the boot-time one. The display lives in `admin::config::catalog_discovery`; `discovery_rows` stays re-exported from `catalog`.
- `CommandDescriptor::with_model_discovery` / `discovers_models`. Only `infra services serve|start` carry the flag; `init_paths` installs the services registry through the runtime's discovery pass for them and through the plain load for every other command, so no other command reaches for the network.

### Fixed

- `infra services serve|start` served only the YAML catalog. The runner's bootstrap installed the process-wide registry with `ServicesBootstrap::try_init` before the runtime reached `try_init_with_discovery`, so the discovery pass was a silent no-op on every boot and the daily job reported the same priced models "will be served after the next restart" on each restart.
- `core content edit` without `--identifier` in an interactive terminal panicked (`Handle::block_on` inside the runtime) instead of prompting; the candidate list is fetched on the async path before the prompt.

## [0.50.0] - 2026-09-10

### Added

- `core services validate` names the missing root config and points at `--base` when a marketplace-only tree is validated on its own, instead of failing inside the loader.
- `core marketplace import --from <dir> --into <dir> [--dry-run] [--strict]` converts a Claude Code `.claude-plugin` authoring tree into a services tree, deriving everything the Anthropic manifests state and taking the rest from strict sidecars.
- `rules` is scaffolded by `cloud init` and is an allowed top-level directory for bundle extraction, alongside `agents` and `skills`.

### Changed

- **Breaking:** the commands that bootstrap secrets are `async` where they were not, following `SecretsBootstrap::init`. Behaviour is unchanged.
- `admin config reconcile` delegates to `systemprompt_security::authz::reconcile`, so the command, a services refresh and the boot step run the same projection with the same ownership scoping.
- The hardened tar extraction that backed `cloud backup` moved into the loader's bundle module and is shared with bundle extraction; the command calls it rather than carrying its own copy.

## [0.48.0] - 2026-09-08

### Changed

- MCP tool probing for `admin agents tools` and `plugins mcp tools` shares one `commands::shared::mcp_tools` module.

### Removed

- The `test-api` Cargo feature and the `runner::test_api` delegating module; routing helpers are public in `runner::{routing, profile_routing}`.

## [0.47.0] - 2026-09-06

### Added

- Migration tombstones reserve single numbers or ranges without SQL. Builds reject reuse, runtime migration execution ignores tombstones and fresh-install stamping skips them.
- `infra logs audit <id>` carries `reasoning_tokens`, and `infra logs request list` renders it as a share of the output figure (`27/200(194r)`) because it sits inside `output_tokens`, not beside it.
- `analytics costs summary` and `analytics requests stats` report `reasoning_tokens`, `cache_read_tokens` and `cache_creation_tokens`.

### Fixed

- **Security:** admin provisioning validates the address before any lookup or write. `get_or_create_admin` accepted any string, so an unvalidated value became an admin identity on the path that mints admin-tier session tokens. It goes through `Email::try_new`, the same validator `--admin-email` already used.
- Migration status distinguishes slot collisions, checksum drift and orphaned applied versions. Both repair modes reject collisions in dry-run and apply operations and identify the tombstone mechanism. Orphans produce nonfatal warnings.
- `migrate-repair --apply` no longer reports success for work it did not do. It printed `0 migration(s) re-applied` because `migrations_run` counted newly-applied pending migrations rather than the drifted ones it had just re-executed; `RepairResult` carries `reapplied` separately, and the reconcile-only path states plainly that no SQL was executed.
- `PendingMigration.no_tx` was hardcoded `false` at both construction sites, so every no-transaction migration was reported as transactional.
- `--content-types ""` no longer writes a template bound to a single empty-string content type. `resolve_content_types` guarded against an empty list, but both paths end in `str::split(',')`, which yields one empty element for an empty string rather than an empty `Vec`, so the guard could never fire. Empties are dropped before the check, which makes the existing refusal reachable.
- `cmd_login`'s usage/exit-64 arm is deleted: `code` was `None` only where `pasted_pat` was `Some`, so it could never be entered. `comprehensive_health_check`'s liveness guard is deleted for the same reason — `get_status` already downgrades a dead-pid row to `Failed`.
- `cloud doctor` falls back to the repository's services tree before giving up on provider credentials. It resolved only the container path, so off-container it warned that credentials were not checked and reported success — which is why nine misconfigured Vertex models passed the gate that exists to catch them.

### Changed

- The setup wizard's prompt module and its prompt helpers are `#[doc(hidden)] pub` so the separate test workspace can drive them through the existing `Prompter` seam. Visibility only.

## [0.46.0] - 2026-09-04

### Added

- `infra logs governance report` rolls up warn-mode governance decisions and gateway safety findings over one window, grouped by policy, tool or user, with CSV output.
- `infra logs trace list --decision <verdict>` filters traces to those carrying a governance decision of that verdict.

## [0.45.0] - 2026-09-03

### Fixed

- `admin setup` no longer splices an `includes:` entry onto the last line of a root services aggregator that ends without a newline. The result parsed as a scalar, so the include was silently never loaded and the next boot was missing a services file.

## [0.44.0] - 2026-09-02

### Added

- `systemprompt admin identity generate [--json]` mints `oauth_at_rest_pepper`, `manifest_signing_secret_seed` and `signing_key_pem` in the encodings the loader expects, so an operator distributes one identity to every replica instead of hand-rolling three secrets in three formats.
- `systemprompt cloud doctor --distributed` reports identity-secret fingerprints (comparable across nodes without revealing the values), the resolved `instance_id`, `trusted_proxies`, whether `database_write_url` is a primary, replica lag on `database_url`, and a `/readyz` probe.

### Fixed

- **Security:** CLI help displays only environment variable names for secret and PII arguments, including database credentials, admin email, provider keys, plugin-token email and the global database URL. Command-tree tests check this rule.
- A cloud profile that resolves to no instance id refuses to boot instead of taking a fresh random identity on every restart.
- MCP child processes are passed `HOSTNAME`, so a spawned server resolves the same replica identity as its parent.
- The service state verifier is scoped by instance; it was judging another replica's rows as stale and rewriting them.

## [0.43.0] - 2026-09-01

### Changed

- `is_fly` becomes `is_deployment_host` through `EnvOverrides`, `ExecutionEnvironment` and the routing policy, and answers from `SYSTEMPROMPT_DEPLOYMENT_HOST` or `FLY_APP_NAME`. The old name described the mechanism rather than the question, which is why the Fly-only assumption went unnoticed; profile routing on a self-hosted deployment now suppresses remote routing correctly.

## [0.42.0] - 2026-08-31

### Changed

- Argument assembly moved out of `runner/args.rs` into `runner/args/assemble.rs`; the module was over the file-size limit. No behaviour changed, but the module path did.
- Session creation reports the profile it resolved against.

## [0.41.0] - 2026-08-28

### Breaking

- **Breaking:** `admin setup` no longer defaults the administrator email to `admin@localhost.localdomain`. A non-interactive run without `--admin-email` fails; an interactive run prompts. The address lands in `system_admin.email`, on the admin `users` row, and on every screen naming the operator — including the bridge device-link consent page, directly above the control that mints a durable personal access token.
- **Breaking:** local-trial session creation resolves the admin by `system_admin.username`, the key the runtime already resolves on, instead of matching the hardcoded `admin@localhost.dev`. A missing admin is an error naming `admin bootstrap` rather than a silently provisioned user with a fabricated address.

### Changed

- `admin config` reconcile prunes `gateway_route` catalog rows the saved profile no longer produces, and validates `roles.yaml` against the routes that profile actually dispatches — a literal `entity_id` naming no live route is rejected instead of minting a dead grant. A profile with no gateway routes leaves the catalog untouched.

## [0.40.0] - 2026-08-26

### Changed

- `admin users role assign` rejects roles outside the closed `UserRole` enum; previously any string was written verbatim into `users.roles` and gated nothing. `admin bootstrap` and `role promote` help text no longer claims to produce a platform admin.

### Fixed

- `admin session login` is exempt from the database-scoped guard, un-breaking cloud session login against profiles with `external_db_access`; auth hints name `systemprompt cloud auth login`.
- MCP streamable-http config passes the bare token to `auth_header` (no more doubled `Bearer` prefix).

## [0.39.0] - 2026-08-25

### Changed

- Routes generated by `admin config gateway route add` and by `admin setup` declare no governance requirement (`requires: None`), leaving residency enforcement to profiles that ask for it.

## [0.32.2] - 2026-08-19

### Added

- `admin setup --admin-email <address>` sets the generated profile's `system_admin.email`; the default remains `admin@localhost.localdomain`.

## [0.32.1] - 2026-08-19

### Fixed

- `admin bootstrap` no longer synthesizes a default owner email that the typed `Email` identifier rejects, which left fresh profiles unable to run `admin session login`. The owner email now comes from the profile's `system_admin.email` or a validated `--email`, and creating the owner row without one is refused; already-bootstrapped installs are unaffected. `admin setup` writes `system_admin.email` into generated profiles.

## [0.32.0] - 2026-08-18

### Breaking

- **Breaking:** `cloud secrets`, `cloud restart`, `cloud domain`, `cloud db`, `cloud tenant cancel`, `cloud auth admin-user`, and the cloud (subscription) variant of `cloud tenant create` are removed. `cloud tenant create` loses `--region`, creates only local Docker or external-database tenants, and no longer requires a cloud login; after migrations it points at `systemprompt admin bootstrap` instead of auto-syncing the cloud user as admin.
- **Breaking:** `cloud auth logout` clears `credentials.json`, `tenants.json`, and tenant-scoped CLI sessions; login/logout no longer post activity telemetry.
- **Breaking:** `infra db migrate-squash` is removed with the squash-baseline machinery; fresh installs stamp all defined migrations as applied instead of executing them.

### Added

- `infra db migrate-repair --reconcile-only` rewrites the stored checksums of drifted migrations without executing any SQL (dry-run without `--apply`); JSON output reports the mode.

### Fixed

- A session store that exists but cannot be parsed now fails profile resolution with a message naming the store file and `admin session switch <profile>`, instead of falling back to profile discovery and reporting "Multiple profiles found". `admin session switch`, `session login`, and the session display commands still recover over a corrupt store.

## [0.31.0] - 2026-08-18

### Added

- `admin users api-key issue|list|revoke` mints, lists, and revokes `sp-live-` personal access tokens directly against the database, with the secret printed once — no identity provider or admin HTTP session required.
- `admin evals run --conversations` judges one transcript per context instead of individual requests; `--context-id` scopes sampling to a single context.

### Changed

- Cloud profile authoring drops a `paths.geoip_database` value pointing outside the container app root instead of carrying a host-local path into the cloud profile.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `cloud tenant create` provisions a Docker PostgreSQL container per tenant instead of one shared `systemprompt-postgres-shared` container holding a database per tenant. A tenant created against the shared container is not migrated — recreate it. It also no longer rewrites the PostgreSQL superuser password on a second run, which invalidated the stored `database_url` of every tenant created before it.

### Added

- `admin config services set --port-offset` and `admin setup --port-offset` set `profile.services.port_offset`, shifting every locally-bound MCP and agent port so two installations on one host can coexist without editing tracked service manifests.

### Fixed

- `infra logs request list` includes cache tokens in the tokens column (`10+42000c/600`). Prompt-cached clients carry tens of thousands of tokens per turn in the cache columns; hiding them made the tokens and cost columns look mutually impossible.
- `infra logs audit` reports `status`, `error_message`, and both cache-token counts, and a non-completed request announces itself in the card title. A failed request previously audited as `0/0` tokens and `$0` with nothing indicating failure.
- `infra logs trace list` excludes log-only traces (no AI requests, no MCP calls, no agent) by default; `--all` includes them. Bridge housekeeping endpoints mint one such trace every few seconds per connected bridge, burying real conversations pages deep.
- A CLI session is bound to the issuer its token was minted under and is discarded when `security.issuer` changes, on both `admin session login` and the implicit path every other command uses; `admin config security set --jwt-issuer` clears the stored session rather than leaving a token every MCP call rejects.
- `admin session login --duration-hours` sets the stored session's expiry as well as the token's; the file entry was fixed at 24 hours.

## [0.29.0] - 2026-08-05

### Added

- `admin evals` command group: `run` launches a judge pass over sampled traffic, `list`/`show` inspect runs and results, `replay` re-runs a run's failures, and `promote` copies an AI request into the golden case set.

### Changed

- `analytics costs summary` widens an empty default window from 24h to 7d, then 30d, until it finds requests, and reports the widened range as `auto_widened_to` in the output. An explicit `--since` or `--until` pins the window and never widens.

## [0.28.0] - 2026-07-31

### Changed

- `analytics costs` and `analytics requests` run their summary and stats views when given no subcommand, instead of exiting 2 with a usage dump. Each wraps its subcommand in `CostsArgs`/`RequestsArgs` and flattens the default view's arguments, so `--since`/`--until` work on the bare command and their clap defaults stay the single source of truth.
- `admin users show` emits the user record itself under `--output json`/`yaml` rather than a presentation card's headed sections, so the provisioning flow that needs a UUID for `admin bridge enroll-cert --user-id` is scriptable without parsing `.sections[]`.

### Fixed

- `infra logs request list` returns the full `request_id` under `--output json`/`yaml`. It was shortened while the row was built, so the machine formats carried an elided value that `infra logs audit` rejects. Truncation is now the terminal renderer's job: `render_table` honours the `width` already carried on `Column`, and the table still shows 12 characters. `infra logs show` likewise printed elided ids inside its `logs trace show <id>` tips, so the command it suggested could not be run.
- `admin bridge issue-code` and `admin bridge enroll-cert` resolve the user before minting, so an unknown reference reports `no user with id, email, or name '<x>'` instead of surfacing a Postgres foreign-key violation naming the constraint and an internal line number. Both accept an id, email, or name, matching `admin users delete`.
- `admin users delete --yes` documents itself in `--help` (it rendered as a bare flag with an empty description), and its confirmation guard runs after the lookup, so a mistyped name reports "user not found" rather than the confirmation error.

## [0.27.0] - 2026-07-29

### Fixed

- `admin session login` works against a cloud profile: the runner no longer canonicalizes container paths (`/app`, …) against the local filesystem, so `infra db query --profile <cloud>` is usable during an incident. `admin session switch` already worked; only `login` was broken.
- `cloud profile create` preserves an existing profile's `paths.geoip_database` instead of authoring `None` over it.

### Changed

- `jobs run` resolves `enforce` and config-declared `parameters` from the scheduler config for each job, matching scheduled runs; explicit `--param` values override config ones. `admin users merge` reports the total rows transferred by the transactional merge.

## [0.26.0] - 2026-07-28

### Fixed

- Auto-provisioning the admin user survives concurrent CLI invocations. Two processes starting against the same database both saw the user as absent and both inserted, and the loser failed with a unique violation. Provisioning now goes through `create_if_absent` and falls back to a lookup by email when another process won the race.

## [0.25.0] - 2026-07-27

### Changed

- The AI-request tables and trace output render `-` for the provider and model of a request rejected before routing, in place of the literal `unknown` those rows used to carry.
- `files upload` detects the content type through `systemprompt_models::mime` rather than its own table, so it names the same type the server stores and serves.
- Command bodies that need an `AppContext` read it from the `CommandContext` they are handed rather than calling `AppContext::new()` themselves. Roughly twenty-five commands across `admin agents`, `admin bridge`, `core content`, `core files`, `infra jobs`, `infra services`, and `plugins mcp` each built a second, independent context, duplicating the bootstrap the dispatcher had already performed. Behaviour is unchanged; the context is now shared.
- The container entrypoint written by `cloud init` and `cloud profile` no longer runs `infra db migrate` before starting the server. `services serve` already migrates in-process, so the schema install and its checksum verification ran twice on every container start. Existing containers keep the entrypoint baked into their image until it is regenerated.

### Fixed

- A table cell whose truncation point fell inside a multi-byte character panicked the rendering. Cells truncate through `systemprompt_models::text::truncate_with_ellipsis`, which cuts on a character boundary.
- The scheduler startup line reads `Scheduler (5 scheduled, 23 available)`. It previously printed only the inventory total, so a deployment with five cron entries reported twenty-three.
- The agent `create`, `edit`, and `delete` commands validate the configuration they just wrote. Each loads the configuration earlier in the same process to resolve its target, so the post-write `ConfigLoader::load` was served the pre-write cache entry and validated nothing. They now use `ConfigLoader::reload`.

## [0.24.0] - 2026-07-26

### Added

- `admin config validate` cross-checks every `jobs[].name` and `bootstrap_jobs` entry in the merged services config against the registered job catalog, so a job name no `submit_job!` registers fails validation instead of aborting scheduler startup on deploy. The catalog is the set of jobs linked into the CLI binary.
- `infra logs request list` shows `user_id` and `actor` (`kind:id`) columns, and `infra logs request show` names the caller. Both surfaces previously omitted the fields entirely, so `--json` emitted objects with no `user_id` key at all.
- `infra logs request list --user <id>` filters to one caller's requests (exact match).

### Changed

- **Breaking:** `cloud db validate` becomes `cloud db doctor`, reconciling a cloud profile's schema against extension declarations. The `--profile` flag is unchanged.

### Fixed

- `infra db doctor` reads only base tables from the live schema, so views are no longer reported as undeclared tables.
- `admin agents logs <agent>` returns only that agent's log lines. The named lookup also matched the catch-all `%agent%` and `%a2a%` module patterns, so every agent's logs came back under the requested agent's heading, and an unknown agent reported logs instead of failing.

### Removed

- **Breaking:** `infra db validate` is removed. Migrate by running `infra db doctor`, which reconciles the live schema against the tables declared by registered extensions.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** `cloud sync` is removed, along with the `push`, `pull`, and interactive-menu subcommands and the `--no-sync`, `-y`/`--yes`, and `--dry-run` flags on `cloud deploy`. Deploys are stateless container rebuilds and no longer pull the tenant's runtime files first. Migrate by running the new `cloud backup` before a deploy if you need a copy of the runtime `services/` tree.
- **Breaking:** `cloud sync admin-user` moves to `cloud auth admin-user`; the flags are unchanged.

### Added

- The deploy preflight fails a cloud profile whose `server.trusted_proxies` does not cover Fly's `fc00::/7` peer range, and warns when it covers the peer range but not Fly's public edge range `66.241.64.0/18`.
- `cloud backup [-p <profile>] [-o <dir>] [--list]` downloads the tenant's runtime `services/` tree into a standalone directory (default `./systemprompt-backup-<timestamp>/`, never the project's own `services/`). `--list` prints the remote manifest without downloading. Extraction keeps the path-traversal guards from the removed sync client: symlinks, absolute paths, `..` components, and entries outside the allow-listed top-level directories are rejected before anything touches disk.

### Changed

- The deploy pipeline (`DeployOrchestrator`, artifact validation, progress seam) moves from the deleted `systemprompt-sync` crate into `cloud::deploy::pipeline`, and its errors are `anyhow` rather than `SyncError`. `DeployRequest` loses `hostname`; `DeployOptions` keeps only `skip_push`.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.21.0] - 2026-07-16

### Breaking

- `serve::execute_with_events` takes a `ServeOptions` struct (`foreground`, `kill_port_process`, `run_migrations`) in place of discrete flags.

### Fixed

- `infra services start` installed extension schemas twice — once during its own bootstrap and again when the API-serve phase built its context; the serve phase now skips the redundant migration run.

## [0.20.0] - 2026-07-15

### Fixed

- Every CLI invocation with a stale persisted session minted a new `CLI Session - {profile}` row in `user_contexts` with no GC path. The three CLI session paths now reuse one stable row per user/profile via `ContextRepository::get_or_create_cli_context`.
- `infra logs trace show <task-id> --json` emitted nothing for AI-task traces; it now emits the serialized trace view as the Trace JSON artifact, matching the log-event-trace path.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.
- rmcp is upgraded to 2.x.

### Changed

- Session, content-source, and tenant identifiers are typed through the command surface, and interactive cloud/web/MCP/admin flows are driven through a `Prompter` seam. No user-facing command behaviour changes.

## [0.17.1] - 2026-06-30

### Changed

- `admin session switch` is metadata-only: it rewrites the active-profile pointer without booting the profile being switched away from, so it works even when the active profile is a cloud target with an expired session. It no longer logs in as a side effect — run `admin session login` to authenticate the target.
- `infra jobs run` confirms before running against a remote/cloud profile; pass `--yes` to bypass the prompt.

### Fixed

- `admin session switch` exits non-zero on failure, and the error shown when a command cannot run against an external/cloud database names the active profile and the remedy.

## [0.17.0] - 2026-06-24

### Changed

- MCP client commands (`plugins mcp`, `admin agents`) connect through the shared reqwest-0.12 streamable-HTTP client rather than rmcp's bundled reqwest-backed transport (rmcp 1.8), removing a duplicate `reqwest` 0.13 from the dependency tree.

## [0.16.1] - 2026-06-22

### Changed

- Generated profiles populate the new EMA fields (`id_jag_ttl_secs`, `TrustedIssuer` allowlists) with their defaults.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

### Changed

- Over-long functions were split into focused helpers to satisfy the workspace's 75-line function ceiling. No behavioural or API change.

## [0.14.0] - 2026-06-01

### Changed

- `admin setup` and `admin config` read and write the new provider registry: the setup wizard, catalog, and profile builders produce profiles with a `providers:` section, and provider selection threads through the merged configuration.

## [0.13.1] - 2026-06-01

### Added

- `admin config` subcommands edit a profile's `gateway`, `governance`, `security`, `secret`, and `catalog` sections in place, validating the result before writing it back.
- `admin setup` accepts `--default-provider` (and offers interactive selection) to designate the gateway default provider, plus a `--force` flag that overwrites existing profile, catalog, and secrets files.

### Changed

- `admin setup` generates a complete, bootable profile — gateway catalog (providers, models, routes), governance and authz sections, and the gateway-required `hook` resource audience — rather than an empty shell.

## [0.13.0] - 2026-05-28

### Changed

- `admin profile show` formats the rendered profile through the new typed `PluginComponentRef` projections so marketplace `mcp_servers`, `skills`, `agents`, and `plugins` lists display as the unified `{ source, include, exclude }` object rather than the legacy flat sequence.
- Bootstrap DDL paths (`commands/admin/setup/**`) widened to write the per-tenant `governance.authz` block expected by 0.13.0 routers when provisioning a fresh database.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Added
- Sync and cloud-deploy commands aligned with the Service-JWT handshake; `admin config validate` exposes the new `JsonSchema`-driven profile validation surface.
- `infra db migrate-repair --apply` subcommand reconciles checksum drift in place (see `systemprompt-database` 0.11.0).

### Changed
- Workspace-aligned release; CLI prose and per-item rustdoc trimmed under the 0.10.x publishing pass.

## [0.10.2] - 2026-05-16

### Changed

- `bootstrap::init_credentials_gracefully` now recovers from any local-mode-recoverable cloud credential error (`CloudError::is_local_mode_recoverable`), broadening the earlier fresh-clone-only handling to also cover expired or invalid credentials.

## [0.9.2] - 2026-05-12

### Fixed

- `bootstrap::init_credentials_gracefully` now pattern-matches `CloudError::CredentialsFileNotFound` directly, restoring fresh-clone bootstrap on local profiles without a credentials file.

### Removed

- Drop unused `init_credentials()` helper.

## [0.4.3] - 2026-04-29

### Added

- `systemprompt admin cowork rotate-signing-key` generates a fresh ed25519 seed, persists it to the secrets file, and prints the base64 public key.

## [0.3.0] - 2026-04-22

### Changed

- Format `admin cowork` commands and regenerate the SQLx offline query cache.

## [0.2.4] - 2026-04-20

### Fixed

- `admin agents registry` now defaults to the active profile's `api_external_url`, honours `--url` as an override, and falls back to `localhost:8080` only when no profile is loaded.

## [0.2.3] - 2026-04-20

### Fixed

- Local-trial profiles no longer require cloud credentials; `create_new_session` routes `SessionKey::Tenant("local_*")` profiles to the local-session path and `resolve_local_user_email` falls back to `admin@localhost.dev` when no hint is provided.

### Changed

- `bootstrap.rs` `is_local_profile` predicate now delegates to `Profile::is_local_trial()`.

## [0.2.0] - 2026-04-15

### Changed

- `cloud profile show` uses `ConfigLoader::load()` in place of `EnhancedConfigLoader::from_env()?.load()`.

## [0.1.24] - 2026-04-14

### Fixed

- Local-only profiles (`cloud.tenant_id` prefixed `local_`, or `cloud.validation: warn`/`skip`) no longer surface a `Cloud credential error: Credentials not initialized` line on startup; the message is downgraded to a `debug!` log.

## [0.1.23] - 2026-04-14

### Fixed

- `admin agents message` and `admin agents task` now send A2A v1.0.0 method names (`SendMessage`, `SendStreamingMessage`, `GetTask`); previous calls were rejected by the server with `Unsupported method`.

## [0.1.21] - 2026-04-02

### Changed

- `admin session login` now connects to the database before checking cached sessions, enabling DB validation.

### Fixed

- Validate cached CLI sessions against the database before reuse; stale sessions are detected and removed.
- Use `ApiPaths` constant for the default agent endpoint in `admin agents create`.

## [0.1.18] - 2026-03-27

### Added

- `cloud tenant` gains `cancel`, `show`, `list`, `edit`, and `delete` subscription commands.

### Changed

- Upgrade to Rust 2024 edition.
- Split large CLI modules into focused files across `tenant`, `secrets`, `services`, and `config` commands.

## [0.1.17a] - 2026-02-26

### Fixed

- Rename `total_cents` to `total_cost_microdollars` in analytics overview to reflect the underlying unit.
- Rename `avg_cost_per_request_cents` to `avg_cost_per_request_microdollars` in the cost summary output.
- `format_cost()` now divides by 1,000,000 (microdollars) instead of 100 (cents).

## [0.1.17] - 2026-02-19

### Added

- `core agents list` command with `--enabled` / `--disabled` filters.
- `core agents show <name>` command for agent details.
- `core agents sync` command for bidirectional disk-database sync.
- `core agents validate [name]` command for configuration validation.

## [0.1.16] - 2026-02-19

### Changed

- Hooks CLI now uses `HookEvent::ALL_VARIANTS` and `matchers_for_event()` rather than hardcoded event-name strings.
- `count_hooks` in `plugin show` iterates the `HookEvent` enum instead of chaining fields manually.

## [0.1.15] - 2026-02-18

### Changed

- Consolidate duplicate `SkillConfig`, `ParsedSkill`, `strip_frontmatter`, and `parse_skill_from_config` into shared types.
- Replace `unwrap_or("")` with explicit error handling in skills list and plugin agent generation.
- Emit `tracing::warn!` for silently skipped YAML parse errors in agent generation.
- Replace magic `"config.yaml"` and `"index.md"` string literals with shared constants.

## [0.1.14] - 2026-02-17

### Added

- `core plugins list` command with `--enabled` / `--disabled` filters.
- `core plugins show <id>` command for plugin details.
- `core plugins validate [id]` command for configuration validation.
- `core plugins generate [--id <id>]` command for marketplace artefact generation.
- `core hooks list` command to list hooks across plugins.
- `core hooks validate` command for hook configuration validation.
- Marketplace JSON generation in `plugins generate` for Claude Code plugin distribution.

### Changed

- Split `plugins/generate.rs` into six focused modules under `generate/`.
- Replace magic string comparisons with `ComponentSource` / `ComponentFilter` enum matching.
- Extract `DEFAULT_AGENT_TOOLS` and `PLUGIN_ROOT_VAR` constants.
- Emit `tracing::warn!` on silent error paths in marketplace and hook scanning.
- Introduce `PluginGenerateContext` to reduce function parameter count.

### Removed

- **Breaking:** `systemprompt core playbooks` subcommand group (`create`, `edit`, `delete`, `list`, `show`, `sync`). Migrate by using `core skills` or marketplace plugins for prompt distribution.

## [0.1.13] - 2026-02-11

### Fixed

- Skip external database URL routing when running on Fly.io; the container must use the internal URL.

## [0.1.12] - 2026-02-11

### Added

- Auto-generate sync tokens during `cloud deploy` when none is configured, saving the token to profile secrets.
- `external_database_url` field in generated cloud profile secrets.
- Cloud profiles with `external_db_access` route CLI commands to the external database URL.

### Changed

- Refactor session login into a reusable `login_for_profile()` helper for profile-specific authentication.
- `admin session switch` now loads secrets directly from the target profile instead of relying on global bootstrap.
- `cloud db` commands use `Secrets::load_from_path()` and `effective_database_url()` rather than manual JSON parsing.

## [0.1.11] - 2026-02-11

### Fixed

- `cloud db` commands now prefer `external_database_url` from `secrets.json`, falling back to `database_url`.
- `--database-url` global flag is now accepted by `cloud db` subcommands.

## [0.1.10] - 2026-02-10

### Fixed

- `cloud tenant create` now waits for backend provisioning to complete via SSE with polling fallback before fetching secrets, fixing a race where credentials were unavailable immediately after checkout.

### Changed

- Version bump for workspace consistency with analytics and content routing changes.

## [0.1.4] - 2026-02-07

### Fixed

- Ensure the `systemprompt_admin` PostgreSQL role exists during local tenant creation; the role is now verified and created via the `postgres` superuser before any database operations.

## [0.1.3] - 2026-02-03

### Added

- Cloud activity tracking for CLI login and logout events via `POST /api/v1/activity`.
- `ApiPaths::ACTIVITY_EVENT_LOGIN` and `ApiPaths::ACTIVITY_EVENT_LOGOUT` constants.

### Changed

- `cloud auth logout` is now async to support activity reporting.

## [0.1.2] - 2026-02-03

### Added

- Initialise logging with the database pool in the `admin agents run` command.

### Changed

- Analytics cost displays use `cost_microdollars` for sub-cent precision.
- Regenerate the SQLx offline query cache.

## [0.1.1] - 2026-02-03

### Added

- Support nested playbook directory structures (e.g. `domain/agents/operations.md`); playbook IDs map underscores to path separators.
- `--domain` flag in `playbooks create` accepts forward slashes for nested paths.
- Auto-load user email from credentials for `admin session login`; `--email` is no longer required.
- Handle orphaned Docker volumes and containers in `cloud tenant create`.
- "External PostgreSQL" option for local tenants to use custom database connection strings.
- New `path_helpers.rs` module with shared ID/path conversion utilities.
- Automatic cleanup of empty parent directories when deleting playbooks.

### Changed

- Playbook scanning uses recursive directory traversal at unlimited depth.
- Reduce scheduler job log verbosity from `info` to `debug`.
- Hide `profile create` from the interactive menu; the command remains available directly.
- Credential errors are now fatal except for `FileNotFound`, which allows local-only mode.
- `cloud status` displays the resolved credentials path using typed paths.
- Local tenant database names include a unique suffix to prevent conflicts across projects.
- Profile bin path resolves dynamically to debug or release based on the newer binary.
- Local tenant creation prompts for database source (Docker or external PostgreSQL).

### Fixed

- Add process existence check before sending `SIGTERM` in MCP cleanup.
- Credentials path resolution uses `ProjectContext` typed paths instead of profile-relative strings.
- Suppress the sync-token warning for local tenants; it only applies to cloud tenants.
- Profile validation no longer fails when only a debug build exists.
