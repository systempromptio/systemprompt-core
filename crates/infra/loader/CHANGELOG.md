# Changelog

## [0.89.0] - 2026-12-16

### Breaking

- `ChildKind` loses `Api` and `api_server_service()` is removed; `identifies_api_server(environ, root)` and `owns_api_server(pid, root)` replace them and `stamp_api_server` takes the root. Migrate by passing the profile's `paths.system`.

## [0.87.0] - 2026-11-24

### Breaking

- Under `on_fetch_failure: use_last_good` a source that fails is held back on its cached bundle and the resolve returns `Fetched` instead of `LastGood`. Migrate by reading `BundleCache::read_refusals()`.
- A cached bundle is checked against `requires_core` before it is reused. Migrate by publishing the source packed for this core before upgrading.
- `BundleCache::gc` takes the `ServicesBundleState` and keeps the bundle each source is recorded on. Migrate by passing the state just written.

### Added

- `SourceRefusal`, `RefusalKind`, `BundleCache::{read_refusals, write_refusals}` and `verify::require_core`. A refusal record that cannot be read is an error.

## [0.81.0] - 2026-11-12

### Breaking

- Secondary bundles must declare every shipped file (`VerifyFailure` gains `UnsafePath` and `UndeclaredOwnership`, `BundleError` gains `FileCollision`), `ConfigLoadError` gains `Interpolation`, and `config_loader::catalog::read_catalog_dir` is removed, and `ChildKind` gains `Command`. Migrate by declaring bundled files and adding the match arms.

### Added

- `ServicesSourceBootstrap::read_composed`; `ConfigLoader::inspecting()` and `verbatim()` reads.

## [0.77.0] - 2026-11-01

### Changed

- Builds clean under stable Rust 1.99.1 clippy; no API change.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `BundleError` gains `NoSharedComposition`.

### Added

- `tree_fingerprint` hashes the path, size and modification time of every file under a directory.

### Changed

- An `api` node with `services.sources` reads the composition a worker recorded in `services.cache_dir` instead of fetching.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `BundleCache::bundle_dir` takes `&ContentHash`, and `owning_bundle_hashes` and `BundleProvenance::content_hash` use `ContentHash`. Migrate by building values with `ContentHash::try_new`.

### Added

- `BundleCache::staging_dir` names a bundle's per-process staging directory.

## [0.73.0] - 2026-10-25

### Breaking

- `bundle::degraded` (`DegradedRecord`, `BundleCache::{read,write,clear}_degraded`): the on-disk record of a fallback boot.
- `ServicesSourceBootstrap` load-validates the composed tree before swapping `current` or writing `state.json`; an unloadable composition falls back per `on_fetch_failure` with an error naming the sources and the loader's file, line and rule.
- `ProfileLoader::load`/`load_and_validate` take the profiles directory and load `<dir>/<name>/profile.yaml` over `<dir>/base.yaml`; `save` writes the overlay; `list_available` lists `<dir>/<name>/profile.yaml`. The `<name>.secrets.profile.yaml` layout is gone.
- The loader reads the model catalog by convention from `services/ai/{credentials,providers,models,deployments,gateway}.yaml` and refuses a catalog section (`credentials:`, `providers:`, `models:`, `deployments:`, `gateway:`) in the root or any include with `ConfigLoadError::CatalogOutsideConvention`; every file is checked by `detect_legacy_shape` and a pre-0.73 tree fails with `ConfigLoadError::LegacyCatalog` naming `systemprompt admin config migrate`. New variants `CatalogDocument` and `Catalog` (boxed); `DuplicateProvider` is deleted.
- `ServicesBootstrap::catalog()` returns the booted `ResolvedCatalog`, resolved with `{install}` expanded from the profile's `site.name` (`services_bootstrap::catalog_context`); `ServicesBootstrap::providers()` is deleted and `try_init_with_discovery` augments a `CatalogDocument`.
- `demote_providers_without_credentials` is deleted: a missing secret is health state, never a catalog rewrite. `config_loader::gateway::backfill_route_ids` and `resolve_file_gateway_includes` are deleted (route ids are declared; overrides resolve beside `services/ai/gateway.yaml`).
- Vertex discovery runs per `(provider, endpoint)`: `discover`/`discover_with` take `&mut CatalogDocument`, `CatalogSource::{matches_endpoint, applies, list}` take a `DiscoveryEndpoint`, `classify`/`classify_discovered`/`merge::record_unseen` key the rate card by `WireProtocol`, the listing token is cached under the credential's `TokenCacheKey`, and `merge::publish` appends one model plus one deployment on the listing endpoint; a retired declared model gets `clients: []` instead of `hidden`.
- `SecurityUpdate::jwt_issuer` is removed, because the issuer is derived from `server.external_url`. `ConfigFingerprint::current` takes `(&Profile, &SecretsService, services_sha)`; `bundle::provenance::owning_bundle_hashes` takes the `&Profile`. `ProfileBootstrapError::{NotInitialized, AlreadyInitialized}` are removed and `PathNotSet` is the only variant. Migrate by setting `server.external_url`, passing the boot context's profile and secrets, and dropping the removed arms.

## [0.71.0] - 2026-10-21

### Changed

- Provider discovery reads a deployment key only through `ProviderEntry::platform_secret`.

## [0.69.0] - 2026-10-15

### Added

- In-memory tarball packing for plugin archives.

## [0.63.0] - 2026-10-07

### Breaking

- **Breaking:** `ExtensionRegistry` is renamed `ExtensionBinaryIndex` and its module `extension_registry` is `extension_binary_index`.
- **Breaking:** `subprocess` is the one process supervisor: it gains `ChildKind::Api`, `api_server_service()`, `stamp_api_server()`/`ApiServerStamp`, `ChildKind::identifies`, and `is_running`, `owns`, `pids_listening_on` and `stop_owned`, replacing the MCP and agent crates' own process-existence, signal and port-lookup helpers.
- **Breaking:** an MCP server declaring `port: 0` is no longer spawnable, and port lookups ignore port 0 and non-listening sockets (`pids_listening_on(0)` returns no holders). Migrate by giving every server a real port.
- **Breaking:** the bundle-verification fallback error keeps the bundle failure as its source, and Vertex discovery errors are typed. Services and wire types come from `systemprompt-manifest` / `systemprompt-wire`; `ConfigValidationError` is now `ServicesValidationError`.

### Changed

- Port lookups run `lsof` on Linux and macOS (`netstat` on Windows); a host without it reports a supervision error instead of a port holder.
- Bundle verification refuses a spec that pins neither a digest nor a key.

### Fixed

- On macOS a zombie that another process has not reaped is detected (`proc_pidinfo` answers `ESRCH` while `kill(pid, 0)` still sees the pid), so a stopper that is not the parent no longer waits out `SIGKILL` and reports `Survived`.

## [0.61.0] - 2026-09-23

### Fixed

- `subprocess::live_pid_is_subprocess` (Linux) judges a process whose environment is unreadable with `EACCES` at once instead of retrying; another user's process is never this supervisor's child, and the retries blocked an async worker for about 100 ms.

## [0.60.0] - 2026-09-23

### Fixed

- A declared Vertex model past its retirement date is marked `hidden` instead of being removed from its provider. Removal left a route whose only models had retired reaching no priced model, and gateway validation — which runs after discovery — then failed the boot. The model leaves every listing, stays priced, and is still logged at error so the operator deletes it.
- `subprocess::live_pid_is_subprocess` (Linux) re-reads `/proc/<pid>/environ`, up to 20 times 5 ms apart, while the process exists, is not a zombie and its environment is empty or unreadable. A process inside `execve` was judged "not ours", so callers skipped the signal and reported a stop they never made.

### Changed

- `vertex_discovery::vertex_host` uses the catalog's `is_vertex_host`; behaviour is unchanged.

## [0.59.0] - 2026-09-22

### Changed

- A Vertex model whose retirement date has passed is removed from the provider, together with any alias declared in its place, rather than kept with a warning, so routing cannot reach a retired upstream at all. Past the retirement date the upstream has switched the model off, so an explicit declaration is not a preference the operator is entitled to keep — it is a route to a guaranteed 404 the caller pays latency for. The removal logs at `error`, because the operator has a catalog entry to delete; inside the notice window (`is_retiring`) nothing changes. 15 requests on one customer instance failed this way.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** `ActiveServicesRoot` gains `base: PathBuf` — the profile services path the composition is layered on (equal to `path` when nothing is composed); struct literals must name it. `bundle::bootstrap` binds the base root beside the composed one.

## [0.54.0] - 2026-09-16

### Added

- `bundle::provenance::{BundleProvenance, SourcesProvenance, sources_provenance, owning_bundle_hashes}`: the composed, base and per-bundle hashes behind the active services tree, read from the bundle cache's `state.json` and cached `bundle.json`, so an inventory observation can record where its declarations came from. Every degraded read (no profile, unreadable manifest, unreadable base tree) is logged.
- `bundle::bootstrap::baked::{is_base, stage_baked_base}`: a profile that pins only kits composes the tree baked into the image as member zero, so ownership and the authz reconcile treat every pinned source as a kit.

### Fixed

- OCI blob pulls follow up to three registry redirects to the storage backend, re-sending the request bare so the registry credential never travels to a host the profile did not name; a longer chain is a fetch error.

## [0.53.0] - 2026-09-15

### Added

- `subprocess` module: the supervised child-process spawner (previously `systemprompt_models::subprocess`). A failure to start the spawner thread is reported on that call and retried on the next, instead of being cached for the life of the process.

### Changed

- `ConfigLoader::load_cached_from_path`, `reload_from_path` and `load_from_content` are always compiled; the `expose-internals` Cargo feature is removed. Migrate by dropping the feature from dependents.
- Catalog discovery propagates an unreadable listing body as a listing error instead of parsing an empty page.
- `ServicesRootBootstrap::install` returns the root that won initialisation.

## [0.51.0] - 2026-09-11

### Added

- `vertex_discovery`: boot-time catalog discovery. `ServicesBootstrap::try_init_with_discovery(augment)` installs the registry through a `DiscoveryFuture` and `ServicesBootstrap::discovery_report()` exposes what it found. `discover(providers, secret, timeout)` decides per provider which `CatalogSource` may list it from the `ProviderCredential` its secret parses into, lists every publisher the embedded `VertexRateCard` names (paged `GET /v1beta1/publishers/{p}/models`, authenticated with the provider's service account), keeps serverless entries, and merges each one the card prices and the documentation still supports into the provider; an explicit catalog declaration always wins and one past the card's retirement line is kept and warned about. `ServicesConfig` is validated again after the merge so an unpriced route is never installed. `discover_with(providers, secret, timeout, Catalog { sources, card }, report)` is the injectable form; `default_sources(card)` builds the shipped source list. `CatalogSource`, `CatalogListing`, `DiscoveredModel`, `LaunchStage`, `DiscoveryError` and `SecretLookup` are public, and `merge::record_unseen` is generic over the set's hasher.
- The rate card is both price list and chat-capable allowlist: the publisher listing is Google's global catalog, not the project's entitlements, and no model is ever called to find any of this out. Unpriced, unpublished, retiring and failed publishers land in the `DiscoveryReport`.

## [0.50.0] - 2026-09-10

### Added

- `ServicesSourceBootstrap` resolves the services root from bundle sources at boot: fetch, verify, compose, swap, record. An empty `services.sources` serves the tree at `paths.services`, which is unchanged behaviour. `ServicesRootBootstrap` holds the resulting `ActiveServicesRoot`, and `ConfigLoader` reads the active root rather than the profile path directly.
- The `bundle` module packs, publishes, fetches and verifies a services bundle: `pack` and `extract` (both moved here, from the sync archive route and the CLI backup command respectively, and parameterised by the allowed directory list), `verify`, `cache`, `compose`, and `source` with HTTPS and OCI transports. OCI speaks the standard Bearer challenge and pulls a single layer of the bundle media type.
- Verification is ordered and every step is fatal: archive digest, manifest signature, per-file checksums, content hash. A bundle that fails any step is never installed and never cached.
- Composition is by id, not last-write-wins. Two bundles claiming the same marketplace, plugin, skill, rule, hook, artifact or base directory is a boot error naming both sources, because preferring one silently would make which access rules an instance enforces depend on the order of a YAML list.
- `ServicesProvenance` records why the active root is what it is — `Bundled`, `Fetched`, `LastGood` or `BundledFallback` — carrying the failure text on the two fallbacks, so an instance serving yesterday's bundle does not read as healthy.
- The cache is content-addressed under `<cache_dir>`, with `current` swapped by `rename` so a reader sees a whole composition or the previous one, never a half-copied tree. It keeps the last two versions per source and the last two composed roots, so a rollback needs no network.

## [0.48.0] - 2026-09-08

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.47.0] - 2026-09-06

### Changed

- providers with unresolved credential references are demoted to `surface: backend` before validation and omitted from model discovery. An uninitialized secret store remains an unknown state. Warnings identify the provider; `cloud doctor` reports missing secret names and checks the repository services tree outside a container.
## [0.44.0] - 2026-09-02

### Changed

- The loader reads the provider catalog and gateway routes from the services tree rather than the profile, and its gateway and catalog tests moved with them.

## [0.38.0] - 2026-08-25

### Changed

- A duplicate skill or plugin id across on-disk catalogue directories is a load error rather than a silent first-wins, and a root-config declaration shadowing an on-disk descriptor is logged.

## [0.30.0] - 2026-08-07

### Added

- A services-config include's `bridge_policy:` block merges into the target when the target declares none, so an instance policy declared once flows through composed configs.
- `profile.services.port_offset` is applied when the services config is loaded, shifting every locally-bound MCP and agent port and both port ranges; the existing port-range and conflict validators police the shifted values.

## [0.25.0] - 2026-07-27

### Added

- `ConfigLoader::reload` re-reads and re-validates the active profile's configuration, bypassing the `ConfigLoader::load` cache and refreshing it with the result. Commands that validate their own write need it, since a cached read after the write would report the pre-write state.

### Changed

- `ConfigLoader::load` memoises its result for the lifetime of the process, keyed by the resolved configuration path. Each call previously re-read the YAML, re-resolved the `includes:` graph, re-walked the skills, plugins, and marketplaces trees, and re-validated the result; boot alone called it a dozen times. A configuration edit now requires a restart. `ConfigLoader::load_from_path` and `ConfigLoader::validate_file` are unchanged and still read from disk on every call.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.

### Changed

- Workspace version bump; no API changes in this crate.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Added

- Services-config loader auto-discovers `<services>/skills/<id>/config.yaml` and `<services>/plugins/<id>/config.yaml` and inserts them into `ServicesConfig.skills.skills` / `ServicesConfig.plugins.plugins` at load time. Marketplace / plugin `skills.include` and `mcp_servers.include` references resolve against the on-disk catalogue without each tenant duplicating every skill or plugin id under `services/config/config.yaml`.

### Changed

- `config_loader::mod` reads `PluginComponentRef` explicitly when materialising `SkillConfig` defaults rather than depending on the type-inferred sequence shape, matching the unified entity-id reference list shape now used across the services config.
- Marketplace validation resolves `mcp_servers.include` ids against the top-level `services.mcp_servers` catalogue at load time, matching the existing `skills` / `agents` / `plugins` shape on `MarketplaceConfig`.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Changed
- Workspace-aligned release. Loader surface unchanged.

## [0.9.2] - 2026-05-14

### Added
- `expose-internals` Cargo feature gating test-only entry points such as `ConfigLoader::load_from_content` for use by dependent crates outside `cfg(test)`.

### Changed
- Split `config_loader` and `extension_loader` into submodules (`includes`, `merge`, `types`, `manifest`, `result`) for clearer separation between parsing, merging, and result types.

## [0.2.0] - 2026-04-15

### Breaking
- **Breaking:** `ConfigLoader` no longer auto-appends discovered agent files to the root `config.yaml` `includes:` list; migrate by listing every include explicitly in `config.yaml`.
- **Breaking:** Removed `EnhancedConfigLoader`, `IncludeResolver`, `ConfigLoader::discover_and_load_agents`, and `ConfigWriter::add_include`; migrate by using `ConfigLoader` directly with explicit `includes:` entries.

### Added
- Recursive `includes:` resolution with cycle detection.

### Changed
- Consolidated config loading into a single `ConfigLoader` with static-method shims preserving the prior public API.

## [0.1.18] - 2026-03-27

### Changed
- Upgraded to the Rust 2024 edition.

## [0.1.1] - 2026-02-03

### Added
- `ExtensionLoader::resolve_bin_directory()` utility that picks `target/debug` or `target/release` based on binary modification time.

### Fixed
- Resolved a clippy `unnested_or_patterns` warning in `resolve_bin_directory`.

## [0.1.0] - 2026-02-02

### Changed
- First stable release at the unified workspace version.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.11] - 2026-01-26

### Removed
- Removed the standalone secrets loader; secrets are now loaded through the config system.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure.

### Fixed
- Schema validation for VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Adopted a distributed schema registration pattern in which each domain crate owns its SQL schemas via the `Extension` trait.

### Removed
- Centralised module loaders previously hosted in this crate.

### Fixed
- Corrected `include_str!` paths that pointed outside the crate directory so the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
