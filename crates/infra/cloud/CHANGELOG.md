# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.88.0] - 2026-11-30

### Breaking

- `CloudCredentials`, `StoredTenant` and `TenantStore` no longer implement `validator::Validate`. Each has an inherent `validate()` returning `CloudStoreValidationError`, with the same rules. Migrate a caller that imported the trait by dropping the import, and one that matched `validator::ValidationErrors` by matching the new enum.

## [0.85.0] - 2026-11-21

### Changed

- Authored profiles set `security.ui_session` to its defaults, which a written profile omits.
- Authored profiles set `security.authorize` to its defaults, which a written profile omits.

## [0.81.0] - 2026-11-12

### Breaking

- `DeployProvider::status` is replaced by `wait_until_ready(ReadinessWait)`, `GitOpsDeployParams.rollout_timeout` is removed, and `TenantHealth` gains `release_confirmed`. Migrate by implementing `wait_until_ready`.

### Changed

- A deploy clears rotation-managed signing keys the local secrets dropped.

## [0.77.0] - 2026-11-01

### Added

- `LoginIo` and `run_operator_login_with` run the operator sign-in with a given callback port and browser opener; the redirect URI names the port the listener bound.
- The rendered Dockerfile takes the profile's `cloud.image`: `base` replaces `debian:trixie-slim` and `packages` are installed after core's own.

### Changed

- The runtime image no longer names `libssl3t64`.

## [0.76.0] - 2026-10-29

### Changed

- Authored profiles carry the default `notifications` block.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `TenantType` is replaced by `HostingProvider` and `StoredTenant::tenant_type` by `StoredTenant::provider`; `is_cloud` is replaced by `is_systemprompt_managed` and `is_self_managed`. Existing `tenants.json` records load unchanged.
- **Breaking:** `default_cloud_trusted_proxies` and `default_local_trusted_proxies` are replaced by `default_trusted_proxies(HostingProvider)`.
- **Breaking:** `CloudError` gains `ProviderNotDeployable`, `DeployNotConfigured`, `GitOps`, `ValuesFile`, `TenantUnready`, `OperatorAuth`, `OperatorEndpoint`, `OperatorEmail` and `OperatorNotAuthenticated`; `CloudPath` gains `OperatorCredentials`, and `ClearedCloudState` gains `operator_credentials_path`.

### Added

- `deploy::provider::DeployProvider`, selected by `DeployProviderKind::for_provider`; `TenantStore::merge_control_plane` and `insert_self_managed`; `CloudProfileBuilder::with_provider` and `with_trusted_proxies`.

### Fixed

- `cloud auth login` drops `systemprompt`-managed tenants the account no longer lists and keeps every self-managed one.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `CredentialsBootstrap::{init, get, try_init, is_initialized, init_empty, expires_within}` are replaced by `load() -> CloudResult<Option<CloudCredentials>>`, an async `require()` and `read_unvalidated()`; `CredentialsBootstrapError::{NotInitialized, AlreadyInitialized}` and `CloudError::{CredentialsNotInitialized, CredentialsAlreadyInitialized}` are removed. Migrate by keeping the value `load` returns and passing it to its consumers.
- **Breaking:** `CloudPlan.id` and `CloudPlanInfo.id` are `CloudPlanId`, and `CloudEnterpriseLicenseInfo.id` is `EnterpriseLicenseId`.

### Breaking

- `LocalProfileBuilder::build` and `CloudProfileBuilder::build` return `ProfileResult<Profile>` with the derived URL fields filled from `server.external_url`.

### Changed

- Authored profiles carry `governance.unapplied_planes` at its default (`warn`).

## [0.71.0] - 2026-10-21

### Changed

- Comments describe current behaviour; no functional change.

## [0.70.0] - 2026-10-18

### Changed

- **Breaking:** cloud profiles written by the builders set `allow_registration` and `allow_dynamic_client_registration` to `false`.

## [0.69.0] - 2026-10-15

### Fixed

- CLI-extension binaries are accepted as Dockerfile `COPY` sources.

## [0.67.0] - 2026-10-13

### Changed

- Generated local and cloud profiles set the new optional `secrets.external` section to `None`.

## [0.66.0] - 2026-10-13

### Fixed

- Generated profiles carry a URL issuer that validation accepts, and profile validation and `cloud doctor` agree on the cloud rules.

## [0.65.1] - 2026-10-09

### Fixed

- `CloudProfileBuilder` and `LocalProfileBuilder` set `security.issuer` to the profile's external URL; the old `systemprompt` / `systemprompt-local` values failed profile validation.

### Breaking

- `constants::profile::{LOCAL_ISSUER, CLOUD_ISSUER}` are removed.

## [0.63.0] - 2026-10-07

### Breaking

- **Breaking:** `CloudTenantInfo.app_id`, `StoredTenant.app_id` and `NewCloudTenantParams.app_id` are `Option<CloudAppId>`. Migrate by wrapping the value in `CloudAppId::new(..)`.
- **Breaking:** `CloudError::Other` is removed and `CloudError::ApiError` is `{ status, code, message }`. Migrate by matching the fields.
- **Breaking:** the short-name re-exports of the cloud API types (`ApiError`, `ApiResponse`, `Tenant`, `TenantInfo`, …) are removed. Migrate to the canonical `Cloud*` names.
- **Breaking:** profile and services types come from `systemprompt-manifest` (`systemprompt_models::{profile, services, …}` → `systemprompt_manifest::{profile, services, …}`); the dockerfile builder's `with_profile` takes a `&ProfileName`.

### Changed

- Credential, tenant and session stores are written owner-only (0600) and published by rename through `systemprompt_config::write_private_atomic`.
- Authored profiles name `database.migrate_on_boot: true`, `server.role: all` and `server.max_in_flight: None`.
- The generated Dockerfile creates `storage/files`, `exports`, `data` and `data/scratch`, so every writable root exists on a read-only root filesystem.
- Error variants keep their cause as a `#[source]`; discarded services-config lookups are logged with `inspect_err`.

## [0.59.0] - 2026-09-22

### Changed

- Authored profiles carry the new `retention` block at its defaults, so a profile this crate writes governs its own deletion windows rather than leaving them to an operator's memory.
- The authored `evaluation` block is `judge`, following the profile rename (`JudgeProfile`).

## [0.55.0] - 2026-09-17

### Changed

- Profile authoring names the `evaluation` and `observability` blocks (`Profile` struct literals).

## [0.54.0] - 2026-09-16

### Removed

- Profile authoring no longer writes an `evaluator` block (`Profile::evaluator` is gone from `systemprompt-models`).

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `SessionStore::load_or_reset` is removed; `load_or_create` surfaces `SessionStoreCorrupted` instead of replacing the index. `CloudError::Deploy.source` is `Option<DeploySource>` (`Io` | `Json`) and `Docker.source` is `Option<std::io::Error>`; `docker_with` takes an `io::Error`.

### Changed

- `CloudError::HttpStatus.body` carries an `<unreadable body: …>` marker when the error response body could not be read.

### Fixed

- The session index and per-session files are created owner-only (0600) from the first byte and published by rename; the previous write-then-chmod left a world-readable window and could overwrite every tenant's session after a corrupt read.

## [0.52.0] - 2026-09-14

### Added

- `DockerCli::preflight_daemon` runs `docker version --format '{{.Server.Version}}'` through the command runner; `build_image` calls it first. On failure the error names the daemon's own message, the `docker` binary `PATH` resolves to, and the `credsStore` in `~/.docker/config.json` — a desktop-app or credential-helper shim ahead of the real binary used to fail `docker build` with a message naming neither.

## [0.50.0] - 2026-09-10

### Changed

- The generated Dockerfile creates the services cache directory, so an instance configured with bundle sources has somewhere to write on first boot. `COPY services` is kept, so an image still carries a baked tree to fall back to.
- The profile builders emit the `secrets.vault` key explicitly rather than relying on the field's absence.

## [0.48.0] - 2026-09-08

### Fixed

- `SessionStore::save` writes its temp file under a per-process name before the rename. The sessions directory is shared by every CLI process of one user, and the fixed `index.tmp` let two concurrent saves truncate and rename each other's file, so one of them failed with a bare `No such file or directory`.

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.44.0] - 2026-09-02

### Changed

- Deployment configuration carries the instance identity and the metrics port, and the generated Fly configuration points its health check at `/readyz` rather than `/health` so a booting machine is not killed mid-migration.

## [0.43.0] - 2026-09-01

### Added

- The generated container Dockerfile writes `SYSTEMPROMPT_DEPLOYMENT_HOST` into both branches of its `ENV` section, so an image deployed anywhere carries the marker that tells a process it is already on the host its profile names. The marker joins `FLY_APP_NAME` in `SYSTEM_MANAGED`, so secret sync treats it as platform-owned and a laptop cannot round-trip its value into a deployment.

## [0.41.0] - 2026-08-28

### Changed

- Dockerfile validation errors name the command that fixes them. The file is generated from the MCP servers declared in `services/`, so it goes stale whenever one is added; the errors pointed at `systemprompt cloud profile create`, which creates a profile rather than re-rendering the Dockerfile of an existing one. They now give `systemprompt cloud dockerfile --profile <name>` and say the file is generated.

## [0.40.0] - 2026-08-26

### Fixed

- Error and warning hints that said `systemprompt cloud login` now name the real subcommand, `systemprompt cloud auth login`.

## [0.32.0] - 2026-08-18

### Breaking

- **Breaking:** The signup path is removed: the `checkout` module (Paddle checkout + provisioning watcher), `tenants::provisioning` (`TenantProvisioningService`, `swap_to_external_host`), the checkout/provisioning SSE streams, and the `create_checkout` / `get_plans` / `report_activity` / `restart_tenant` / `retry_provision` / `unset_secret` / `set_external_db_access` / `list_secrets` / custom-domain / `cancel_subscription` API methods. The `CheckoutFlow`, `SseStream`, and `ProvisioningFailed` error variants and the `constants::checkout` / `constants::regions` modules are gone.

- **Breaking:** `SessionStore::load` returns `CloudResult<Option<Self>>`: a missing store file is `Ok(None)` and an unparseable one is the new `CloudError::SessionStoreCorrupted`, which names the file and the `admin session switch` recovery command. `load_or_create` now propagates that error instead of substituting an empty store. Migrate by handling the error, or use the new `load_or_reset` in flows that overwrite the store anyway.

### Added

- `SessionStore::load_or_reset` returns a fresh store when the on-disk one is missing or unreadable, for recovery flows that rewrite it.
- `clear_cloud_state` removes `credentials.json`, `tenants.json`, and tenant-scoped CLI sessions in one call; `SessionStore::remove_tenant_sessions` deletes every tenant-keyed session while local sessions survive.

### Fixed

- Older session stores missing `version`, `sessions`, `active_key`, or `updated_at` now parse via serde defaults instead of failing outright, and a store written by a newer CLI is rejected with `SessionVersionMismatch` rather than misread.

## [0.31.0] - 2026-08-18

### Changed

- The generated deploy image is based on `debian:trixie-slim` (glibc 2.40) with `libssl3t64`, so a `systemprompt` binary built on a glibc 2.39 host no longer fails at container start.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `StoredTenant::new_local_shared` is renamed to `new_local_docker`, `shared_container_db` to `docker_project`, and `uses_shared_container` to `uses_managed_container`; the field names a compose project rather than a database inside a shared server. `SharedContainerConfig`, `TenantDatabaseMapping`, and the shared-container helpers are removed in favour of `TenantContainer` with the `start_project` / `remove_project` lifecycle.
- **Breaking:** `SessionStore::get_valid_session` and `get_valid_session_mut` take the current `security.issuer`, and `active_session` is replaced by `active_session_for_profile_discovery`, which performs no issuer check and must not be used to authorize a request.
- **Breaking:** `CliSession` gains an `issuer` field and its on-disk version moves to 6; a version-5 `index.json` entry is rejected rather than migrated, so the next command mints a fresh session. `CliSession::builder` and `CliSessionBuilder::new` take a `SessionBinding` in place of a bare `ProfileName`.

## [0.27.0] - 2026-07-29

### Fixed

- `CloudProfileBuilder` accepts `with_geoip_database`, and the profile-authoring CLI passes an existing profile's `paths.geoip_database` through, so re-authoring a cloud profile no longer silently wipes an operator's hand-set GeoIP database path.

## [0.23.0] - 2026-07-24

### Added

- `trusted_proxies` module with topology-correct defaults: `default_cloud_trusted_proxies()` (private + Fly 6PN + Fly public edge + Cloudflare ranges), `default_local_trusted_proxies()` (loopback + RFC1918), `covers_fly_peer()`, and `covers_fly_public_edge()`.

### Changed

- `CloudProfileBuilder` and `LocalProfileBuilder` emit the new trusted-proxy defaults instead of an empty list.

### Security

- Cloud trusted-proxy defaults include Fly’s public `66.241.64.0/18` range and private `fc00::/7` range. Existing profiles require an explicit `server.trusted_proxies` update; `cloud doctor` reports a missing public range.

### Fixed

- `CloudApiClient::exchange_token` sends the required `client_id` (`sp_web`) in the RFC 8693 token-exchange form. The token endpoint has required it since the grant handler was tightened, so every tenant-scoped call failed with `400 client_id: is required`.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.20.0] - 2026-07-15

### Changed

- Dropped the unused `systemprompt-config` dependency.

## [0.19.0] - 2026-07-02

### Breaking

- `StoredTenant.id`, `NewCloudTenantParams.id`, and `ResolvedTenant.id` are `TenantId` (were `String`), and `TenantStore::find_tenant` takes `&TenantId`.
- `CloudCredentials.user_email` is `Email` and `api_token` is `CloudAuthToken`; `CloudCredentials::token()` returns `&CloudAuthToken`.
- The on-disk JSON wire format is unchanged — typed IDs serialize as plain strings, proven by byte-identity round-trip tests.

## [0.16.1] - 2026-06-22

### Changed

- Authored tenant profiles populate the new `SecurityConfig.id_jag_ttl_secs` field with its default.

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
- Workspace-aligned release. Cloud deployment tenancy is unchanged; the tenancy strip in `domain/ai` and `domain/oauth` covers the runtime data plane only.

## [0.9.2] - 2026-05-14

### Changed
- Normalize changelog formatting and section headings.

## [0.1.24] - 2026-04-14

### Added
- Add `CredentialsBootstrap::init_empty()` to mark credentials as intentionally absent for local-only profiles so `get()` returns `Ok(None)` instead of `Err(NotInitialized)`.

## [0.1.18] - 2026-03-27

### Changed
- Upgrade to Rust 2024 edition.

### Fixed
- Fix CLI session store edge cases.

## [0.1.4] - 2026-02-11

### Changed
- Add 10s connect timeout and 30s request timeout to the cloud API HTTP client.

## [0.1.3] - 2026-02-03

### Added
- Add `CloudApiClient::report_activity()` for sending activity events to the management API.
- Add `post_no_response()` helper for POST requests without a response body.

## [0.1.1] - 2026-02-03

### Changed
- `get_cloud_paths()` now resolves via `ProjectContext` and the typed `ProjectPath` enum.
- Credentials always resolve to `.systemprompt/credentials.json` via `ProjectPath::LocalCredentials`.
- Add `CloudPaths::from_project_context()` constructor for typed path resolution.

### Removed
- Remove profile-relative path resolution from `get_cloud_paths()` in favour of `ProjectContext::discover()`.

## [0.1.0] - 2026-02-02

### Changed
- First stable release; align all crates at 0.1.0.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.11] - 2026-01-26

### Changed
- Improve `SessionStore` management and key handling.
- Refactor CLI session store for reliability.

## [0.0.4] - 2026-01-23

### Added
- Add `cancel_subscription` method to `CloudApiClient`.
- Add `update_from_tenant_info` to preserve credentials during tenant sync.

### Fixed
- Fix schema validation for VIEW-based schemas.
- Add migration system infrastructure.

## [0.0.2] - 2026-01-22

### Changed
- Implement distributed schema registration; each domain crate owns its SQL schemas via the `Extension` trait.

### Removed
- Remove centralized module loaders from `systemprompt-loader`.

### Fixed
- Fix `include_str!` paths that pointed outside the crate directory.
- Ensure the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
