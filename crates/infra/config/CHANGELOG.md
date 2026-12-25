# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Breaking

- `Config` gains `api_key_issuable_purposes`. Migrate a struct literal by adding the field.

### Added

- `security.api_keys.issuable_purposes` and the token key algorithm in the security config.

## [0.85.0] - 2026-11-21

### Added

- `build_from_profile` carries `security.ui_session` onto `Config::ui_session`.
- `build_from_profile` carries `security.authorize` onto `Config::authorize`.

## [0.81.0] - 2026-11-12

### Breaking

- The `SYSTEMPROMPT_SUBPROCESS` secrets path is removed: `resolve_source` drops `is_subprocess` and `ResolvedSource::SubprocessEnv` is removed. Migrate by giving such a profile `secrets: { source: env }`.
- `build_from_profile` takes `&ConfigCredentials`, and `Secrets::to_subprocess_env` is replaced by grant-scoped `SecretsService::child_env`. Migrate by declaring `secrets:` grants on MCP servers and agents.

## [0.77.0] - 2026-11-01

### Changed

- Builds clean under stable Rust 1.99.1 clippy; no API change.

## [0.76.0] - 2026-10-29

### Fixed

- Vault read retries jitter each delay.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** a profile with `secrets.source: file` reads its secrets file on every host; `OAUTH_AT_REST_PEPPER` in the environment no longer substitutes environment secrets.
- **Breaking:** `SecretsBootstrapError` gains `LicenceSigningSecretRequired`.

### Changed

- `POD_NAME` is the first stable instance-id source, ahead of `HOSTNAME` and `FLY_MACHINE_ID`.

## [0.73.0] - 2026-10-25

### Breaking

- `ProfileBootstrap` loads the layered profile (`Profile::load_from_path`).
- `ProviderCatalogService` edits the four catalog registries of a `CatalogDocument` (credentials, providers with endpoints, models, deployments) instead of a `ProviderRegistry` list: `upsert_/remove_{credential, provider, endpoint, model}` take a `CatalogContext`, apply each edit to a copy, re-resolve it and refuse (`ConfigError::CatalogRefused`) when the result does not build. `CredentialSpec`, `ProviderSpec`, `EndpointSpec` and `ModelSpec` (a model upsert takes its deployments and an optional price) keep every field they leave unset, so an upsert never drops a credential, user agent, headers, betas or resilience. `read_catalog` / `write_catalog` read and write the `services/ai` files (`gateway.yaml` is never written). `ConfigError::ModelNotFound` no longer names a provider; `CredentialNotFound`, `EndpointNotFound`, `ModelWithoutDeployments`, `CatalogRefused` and `CatalogDocument` are new.
- `SecurityUpdate::jwt_issuer` is removed, because the issuer is derived from `server.external_url`. `ConfigFingerprint::current` takes `(&Profile, &SecretsService, services_sha)`; `bundle::provenance::owning_bundle_hashes` takes the `&Profile`. `ProfileBootstrapError::{NotInitialized, AlreadyInitialized}` are removed and `PathNotSet` is the only variant. Migrate by setting `server.external_url`, passing the boot context's profile and secrets, and dropping the removed arms.

### Fixed

- `ProviderCatalogService::upsert_provider` keeps the existing entry's credential source, user agent, forwarded headers, extra headers and accepted betas instead of resetting a personal provider to Platform.

## [0.72.1] - 2026-10-22

### Changed

- Catalog-built provider entries set `credential_from: None`.

## [0.71.0] - 2026-10-21

### Changed

- The provider catalog skips `credential: user` providers and reads a deployment key only through `ProviderEntry::platform_secret`.

## [0.70.0] - 2026-10-18

### Added

- A configuration fingerprint for `/readyz` and `systemprompt_config_info`.
- `database_session_url` secret and `paths.data` resolution.

### Changed

- A secrets reload that changes `database_write_url` or `database_session_url` is refused; restart to adopt them.

## [0.67.0] - 2026-10-13

### Added

- `register_secrets_source!` (`SecretsSourceRegistration`): a linked crate provides the secrets document for a profile with `secrets.source: external`, resolved by `build_external_provider` at the same fail-closed precedence as Vault; `registered_external_kinds` lists what is linked and `process_env_lookup` is the environment the provider reads.
- `SecretsBootstrap::reload` (`ReloadOutcome`), `generation`, `status` (`SecretsStatus`) and `refresh_interval`: the in-memory store keeps its `&'static` accessor but can be swapped at runtime. `diff_secrets` names the changed keys, and a reload is refused when a pinned identity key would change: master key, pepper, manifest seed, database URL, `signing_key_pem` or `jwt_secret`.

### Changed

- `ResolvedSource` gains `External(ExternalSecretsConfig)`.

## [0.66.0] - 2026-10-13

### Changed

- reqwest 0.13 on ring, with no aws-lc.

## [0.63.0] - 2026-10-07

### Breaking

- **Breaking:** `ConfigError::Other` is removed (use `ProfilePathWithoutParent` or `SecretsFileNotObject`); `ConfigError::ProviderNotFound.name` is `ProviderId` and `ModelNotFound` is `{ id: ModelId, provider: ProviderId }`. `ProfileBootstrapError::{ValidationFailed, LoadFailed}` and `ConfigValidationError::Schema` are removed. `VaultError::Exhausted` carries `last: VaultAttemptFailure` and `VaultError::Transport` is new. `DiscoveryError::Unusable` is replaced by `NotVertexHost { endpoint }` and `BearerRequired`. Migrate by matching the typed variants.
- **Breaking:** `SecretsError::Invalid` is replaced by `PepperTooShort { min, actual }`.
- **Breaking:** `ConfigError::InvalidDatabaseUrl` wraps the renamed `GlobalConfigError` (formerly `systemprompt_models::errors::ConfigError`).
- **Breaking:** `ensure_state_dirs_writable` takes `&[WritableRoot]` (from `AppPaths::writable_roots(role, services_cache)`) instead of `&[&Path]`, and `StateDirError` gains `name`. `StoragePaths::scratch()` is new.
- **Breaking:** the legacy `.env` deployment pipeline (`ConfigService`, `ConfigValidator`, `ConfigWriter` and their types) is removed, dropping the config → logging dependency. `SecretsValidationMode` is no longer consulted: every secrets failure is logged once and aborts.
- **Breaking:** services manifest, profile and validator types come from `systemprompt-manifest`, and provider wire types from `systemprompt-wire`. Migrate by renaming `systemprompt_models::{services, profile, …}` paths to `systemprompt_manifest::…`.

### Added

- `create_state_dir` and `ensure_state_dirs_writable` create and write-probe runtime-state directories, failing with `StateDirError` / `StateDirsError` that name the directory, its owner and the process uid. The boot probe covers every writable root for the node's role (`system.logs`, `storage.files`, `storage.exports`, `storage.data`, `storage.scratch`, plus `web.dist` and `services.cache_dir` on `all`/`admin` nodes).
- `write_private_atomic` creates secrets, private keys and tokens 0600 and publishes them by rename; used for the `secrets.json` seed rewrite and the RSA private key PEM.

### Changed

- An unknown host in a skill's `hosts` list is a validation error.
- The loaded-secrets summary is logged as a structured field; error variants keep their cause as a `#[source]`.

## [0.62.0] - 2026-09-25

### Added

- `generate_master_key` and `decode_master_key`: the single generator and decoder for `encryption_master_key`.

### Changed

- `SecretsBootstrap::init` refuses a missing or malformed `encryption_master_key` before migrations (`EncryptionMasterKeyRequired`, `EncryptionMasterKeyInvalid`).

## [0.61.0] - 2026-09-24

### Changed

- A provider entry built from a catalogue spec carries `accepted_betas: None` (no declared `anthropic-beta` allowlist).

## [0.59.0] - 2026-09-22

### Added

- `StoragePaths::data()` (`{paths.storage}/data`) is the writable runtime-state directory the server passes to the gateway accounting journal, which previously derived its root from the profile file path and failed boot on a read-only profile mount.

### Changed

- `Config.rate_limits` is `profile::RateLimitsConfig`; the conversion in `config_loader` is an assignment rather than a hand-written `From` between two field-for-field twins whose defaults nothing kept in step.

## [0.58.0] - 2026-09-21

### Changed

- Models added through `ProviderCatalogService` default to visible discovery entries under the new `ProviderModel::hidden` contract.

## [0.56.0] - 2026-09-18

### Changed

- `ProviderCatalogService::upsert_provider` preserves an existing provider's `display_name` and `description` across a re-upsert, the way it preserves `models` and `governance`.

## [0.54.0] - 2026-09-16

### Added

- `build_config` carries `profile.security.allow_dynamic_client_registration` into `Config::allow_dynamic_client_registration`.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `init_config` and `init_config_from_profile` are removed; `try_init_config` is the one entry point. `SecretsBootstrap::require` (identical to `get`) is removed.

### Added

- `VaultError::Body` — a Vault response whose body could not be read is reported instead of being treated as an empty response.
- `paths` module: `AppPaths` and the build / system / storage / web path resolvers (previously `systemprompt_models::paths`).

### Fixed

- With the `env` secrets source, only an absent secrets file falls back to the environment; a malformed or unreadable file is reported as `InvalidSecretsFile` instead of silently booting on environment values.

## [0.52.0] - 2026-09-14

### Changed

- `resolve_instance_id` passes the process-environment lookup into `stable_instance_id`; `HOSTNAME` is still the replica identity when `server.instance_id` is absent. No behaviour change.

## [0.50.0] - 2026-09-10

### Added

- `secrets.source: vault` loads the secrets document from a HashiCorp Vault or OpenBao KV v2 path instead of a file or the environment. `VaultKvProvider` implements the new `SecretsProvider` trait, authenticating by token, AppRole or Kubernetes service account, and one KV document holds the whole `secrets.json` shape. The profile's `keys:` map redirects individual entries to another KV path and field, so identity material shared across instances lives in one place.
- `resolve_source` is the precedence decision as a pure function of the profile and three observed facts, so the ordering can be exercised without touching the environment, the filesystem or the network. Highest first: subprocess environment, `source: vault`, deployment-host environment, `source: env` locally with a file fallback, `source: file`. A Vault source deliberately outranks the deployment host so a container is never silently downgraded to whatever credentials the host carries.
- `SecretsDocument` and the `sources::{env,file}` modules split the former monolithic loader into one module per source.

### Changed

- **Breaking:** `SecretsBootstrap::init` and `try_init` are `async`. Only the Vault source awaits anything; every other path resolves without yielding. Migrate by adding `.await` at the call site.
- A Vault fetch failure aborts the boot under every `SecretsValidationMode`, including `skip`. There is no environment fallback: falling back would start the process on whatever stale credentials the host happened to carry, and start it successfully. `validation` governs how a loaded document is checked, not whether a source may be abandoned.
- Vault errors never carry a response body or a token. They name the address, mount, path and auth method. The client follows no redirects, holds the token in zeroizing memory for the length of the fetch, and retries only connect failures, 5xx and 429.

## [0.48.0] - 2026-09-08

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.44.0] - 2026-09-02

### Added

- `resolve_instance_id`: an explicit `server.instance_id` wins, `HOSTNAME` is accepted, and a random per-boot id is tolerated only for local profiles — a cloud profile without one is a boot failure.
- `server.metrics_port` and a `storage: { backend, shared }` section, both validated in `Profile::validate` rather than checked at the point of use.
- Identity secrets (`oauth_at_rest_pepper`, `manifest_signing_secret_seed`, `signing_key_pem`) are configuration inputs every replica must agree on, not values a node generates for itself.

### Changed

- The provider catalog and gateway routes move out of the profile and into the services tree, beside the catalog they reference.

### Fixed

- The authz chain-cache guard is released before the reload it triggers, which could otherwise deadlock a reload against its own read.

## [0.43.0] - 2026-09-01

### Changed

- The secrets loader decides it is on the deployment host through `systemprompt_models::subprocess::is_deployment_host` instead of reading `FLY_APP_NAME` directly, so a self-hosted container that sets `SYSTEMPROMPT_DEPLOYMENT_HOST` loads its secrets from the environment the same way a Fly one does.

## [0.39.0] - 2026-08-25

### Fixed

- `ProviderCatalogService::upsert_provider` preserves a provider's declared `governance` posture across an upsert. It already carried the model list forward; dropping the posture would have silently downgraded a route's residency guarantee on the next catalogue write.

## [0.33.0] - 2026-08-20

### Added

- `security.login_page_url` is read from the profile (env: `LOGIN_PAGE_URL`) into `Config`.

## [0.23.0] - 2026-07-23

### Added

- A warning is logged when a cloud profile is loaded with an empty `server.trusted_proxies`.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.

### Changed

- Workspace version bump; no API changes in this crate.

## [0.16.1] - 2026-06-22

### Changed

- The built `Config` now carries `id_jag_ttl_secs` resolved from the profile's `security` section.

## [0.16.0] - 2026-06-22

### Breaking

- Error enum tuple variants that wrapped a bare message string are now struct variants with a named `message` field; match arms and constructors change from `Error::Foo(msg)` to `Error::Foo { message: msg }`.
- The minimum supported Rust version is 1.88.

## [0.14.0] - 2026-06-01

### Changed

- The profile loader validates the provider registry before any layer that references it, and resolves the gateway section against the registry rather than against an embedded catalog directory.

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
- Config types now derive `JsonSchema` (via `systemprompt-models`), so the loaded profile can be introspected and validated against a generated schema document.

## [0.9.2] - 2026-05-14

### Added
- Introduce `BootstrapSequence` type-state helper that enforces profile-before-secrets ordering at compile time.
- Add `SkillConfigValidator` implementing `DomainConfig` to walk `skills/` and report missing or malformed manifests.
- Expose `profile_gateway` module and `load_profile_with_catalog` for catalog-aware profile loading.

### Changed
- Relocate profile and secrets I/O from `systemprompt-models` into this crate so the bootstrap layer owns disk access.
- Replace ad-hoc error returns with the unified `ConfigError` / `ConfigResult<T>` API composing bootstrap, profile, secrets, schema-validation, and `serde`/`std::io` errors via `#[from]`.
- Tighten module visibility: `config_loader`, `profile_loader`, `services`, and `skill_validator` are now crate-private with re-exports through `lib.rs`.

## [0.1.18] - 2026-03-27

### Changed
- Upgrade to Rust 2024 edition.

## [0.1.0] - 2026-02-02

### Changed
- Align all workspace crates at the 0.1.0 release milestone.

## [0.0.13] - 2026-01-27

### Changed
- Bump version for workspace consistency.

## [0.0.3] - 2026-01-22

### Added
- Add migration system infrastructure.

### Fixed
- Fix schema validation for VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Implement distributed schema registration so each domain crate owns its SQL schemas via the `Extension` trait.
- Remove centralised module loaders from `systemprompt-loader`.

### Fixed
- Fix `include_str!` paths that pointed outside the crate directory.
- Ensure the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
