# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Changed

- The signed bridge manifest envelope carries `signatures`, a list of algorithm, key id and signature entries; the gateway emits one Ed25519 entry and keeps the single `signature` field for installed bridges.

## [0.86.0] - 2026-11-23

### Added

- A managed MCP server in the bridge manifest lists the enabled toolsets it hosts (`ManagedMcpServer::toolsets`).

## [0.81.0] - 2026-11-12

### Changed

- Outbound fetches go through the loopback policy and honour a configured forward proxy.

## [0.77.0] - 2026-11-01

### Added

- The signed bridge manifest carries a per-tool `tool_policy` for every `tools:` entry that declares one, alongside the server default under `*`.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `ImportWarning` gains `RulesMissOpenCode`, `MissingSkillManifest`, `MissingReference` and `SiblingSkillPath`. Migrate by adding arms (or a wildcard) to exhaustive matches.

### Changed

- Import accepts `cowork` in a skill's or rule's `hosts`, copies a plugin's `hosts/` tree without its development files, and refuses a marketplace whose `opencode:` themes no plugin ships at the pinned sha256.
- `core marketplace import` reports a skill directory without `SKILL.md`, a cited `references/…` path the skill does not carry, and a `../` path out of the skill directory; `--strict` refuses each.

### Fixed

- Import keeps a rule's frontmatter `hosts` and copies a plugin's `hosts/` tree, so host-targeted rules and host-native files reach the bundle.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `list_skill_resolutions`, `list_skill_resolutions_for` and `revoked_skill_keys` are `list_resolutions(owner, kind)`, `list_resolutions_for(owner, consumer, kind)` and `revoked_keys(owner, consumer, kind)`, `SkillResolutionRow` is `ResourceResolutionRow`, and `CatalogContent::{with,without}_organization_skills` are `{with,without}_organization_resources`. Migrate by passing `ResourceKind::Skill` for the previous behaviour.
- **Breaking:** a managed plugin or rule (`ResourceKind::Rule`, migration `020_managed_rule_kind`) is withheld from the catalogue unless the consumer resolves it to a published generation, and a resolved one is served from its verified revision.
- **Breaking:** `PublicationRequest` gains `cohort: Option<CohortSelector>`, and `expected_generation` is compared against the resource's latest publication generation, base or cohort. Migrate by adding `cohort: None` and reading `ManagedRepository::publication_head_generation` before publishing.
- **Breaking:** `bridge_user_host_prefs.host_id` and `bridge_user_host_model_prefs.host_id` are constrained to the seven host ids (migration `021_bridge_host_prefs_host_check`); rows naming any other id are dropped.
- **Breaking:** `TaskState::from_str` is the one task-state parser and retired serde aliases are removed.
- `BundleContent` gains `managed_plugin_files: &BTreeMap<PluginId, RevisionFiles>`, so a managed plugin's files come from its published revision as managed skills' do. Migrate by adding `managed_plugin_files` to struct literals (an empty map when no managed plugin is resolved).

### Added

- `PublicationGate` and `register_publication_gate!`: extension-registered checks that run before a publication is recorded (migration `018_publication_gate` records the admitting gate and evidence digest).
- Cohort publication through `marketplace.rings` (migration `019_publication_cohorts`); `Withdraw` with a cohort clears that override.
- `ManagedRepository::with_publication_policy` and `PublicationPolicy::{new, discover}`.

### Changed

- Migrations 018 to 020 declare a measured `@cost`.
- `ManagedRepository` owns the base-tree hash memo and the verified-revision memo.
- `systemprompt_marketplace::inventory` re-exports an explicit item list instead of a glob.

## [0.71.0] - 2026-10-21

### Added

- `NativeGitSourceCapture::with_certificate_authority` trusts a private Git host's CA for `ls-remote` and fetch.

### Changed

- Governance types are imported from `systemprompt-governance`.

## [0.69.0] - 2026-10-15

### Added

- Manifest schema 2: a plugin-delivered skill may name the plugin `SKILL.md` that carries its body instead of inlining it; the body is dropped from the manifest only when that file provably yields it.
- Content-addressed plugin bundles for archive downloads and conditional manifest fetches.

### Changed

- `MarketplaceCache` makes per-user catalogue rebuilds single-flight (`rebuild_gate`, `resolved_built_since`).

## [0.66.0] - 2026-10-13

### Changed

- **Installation coverage is a drained projection.** `refresh_managed_installation_coverage(keys)` (schema `managed_installation_coverage_queue.sql`) rebuilds the queued owners; statement triggers on `managed_installation_receipts`, `managed_consumer_grants`, `managed_publication_selections` and `user_device_certs` queue the owners each change touched on the `managed_installation_coverage` projection. `ManagedRepository::refresh_installation_coverage(owner)` keeps its signature and calls the projector for one owner. Migration 017 queues every owner once.

## [0.63.0] - 2026-10-07

### Breaking

- `capture_skills` takes `&[SkillId]`, and `CapturedSkills::skills()` and `ImportedSkills.revisions` are keyed by `SkillId`; `render_marketplace_json` takes `&MarketplaceId`; `MarketplaceFilterError::{UnknownUser, Policy}` and `MarketplaceError::Validation` are removed; `MarketplacePluginEntry.author` is `Option<PluginEntryAuthor>` (use `author_name()`/`author_email()`). Catalog-entry YAML with a wrong-typed `enabled`, `id` or `file` is now an error.
- `ManagedSkill` gains `frontmatter: Option<serde_yaml::Mapping>`; a struct literal must name it (`frontmatter: None` keeps the old behaviour).
- `NativeGitSourceCapture` is built with `NativeGitSourceCapture::new(scratch_root)` and is now public; `ManagedRepository::sync_git_source_with_credential` and `GitSourceOrchestrator::new` take the scratch root; `ImportOptions` gains `scratch_root` and is no longer `Copy` or `Default` (use `ImportOptions::new(scratch_root)`). `import_anthropic_tree_with` takes the `GitSourceCapture` to fetch with.
- Manifest types are imported from `systemprompt-manifest`.

### Added

- Authored `SKILL.md` frontmatter beyond the platform-owned keys is kept by `core marketplace import` under `frontmatter` in the skill's `config.yaml`, carried on the manifest and written into the disk bundle and consumer installation plans; a skill's `sha256` covers it.
- `DevFileFilter` (`dev_files`): skill `README.md`, `tests/`, `test/`, `fixtures/`, `__tests__/` and `*.test.*`/`*.spec.*` files are excluded by default, extendable with a kit-root `.systempromptignore`. Captured file sets shrink, so bundle and revision digests change once on upgrade. Adds a `globset` dependency.
- Plugin entries naming a `github`, `url` or `git-subdir` source are vendored at import from the commit named by `sha` (unpinned is `ImportWarning::RemotePluginUnpinned`); the import report gains an `upstream` row.
- `"mode": "pass_through"` entries become `MarketplaceConfig.external_plugins` and must pin a full commit `sha`.
- `marketplace.claude_code.skill_listing_budget_chars` and `ref` on external marketplace `github`/`git` sources.
- A kit's hook `timeout` is carried into the hook's `config.yaml`.
- An unknown host in a skill's `hosts` list is a validation error.

### Changed

- Git checkouts and import staging use `{paths.storage}/data/scratch` instead of the system temp directory.
- Managed and inventory SQL live in repository modules; inventory records are compared as typed values; git output readers use scoped threads; errors propagate without log-and-propagate.

### Fixed

- `MarketplacePluginEntry::local_path` no longer reads the `path` of a `git-subdir` source as a local folder; `plugin_source` reads `source` into `PluginSource::{Default, Local, Remote, Unsupported}`.
- A `SKILL.md` whose authored frontmatter does not parse fails the consumer plan as `Integrity`.

## [0.60.0] - 2026-09-23

### Breaking

- Removed with the managed HTTP admin surface and the never-called invocation paths: `ManagedRepository::{attribute_invocation, record_consumer_invocation, consumer_invocation_status, consumer_session_status, consumer_receipt_status, issue_api_consumer_credential, installation_coverage_status}`; the types `InvocationAttribution`, `InvocationAttributionRequest`, `AttributionStatus`, `TrafficClass`, `ConsumerInvocationRequest`, `ConsumerAttribution`, `CredentialIssueStatus` and `InstallationCoverageStatus`. Binding a session no longer re-attributes invocation evidence.
- `managed_invocation_attributions` is no longer created by core; it was never written. Migration 016 drops it together with `managed_api_operations` and the consumer invocation evidence, attribution projection and attribution history tables, except one a consumer view still reads, which the consumer drops after redefining the view.
- `refresh_installation_coverage` returns how many resources' coverage changed. It writes the coverage state only on a change and sends no `pg_notify('feedback_snapshots', …)`.
- `OrganizationSkillResolver::resolve_skill_for_catalog`, `MarketplaceCache::resolved_len` and `MarketplaceService::validate_referential_integrity` are removed; only tests called them. Catalogue inclusion goes through `with_organization_skills`, and services validation through `ServicesConfig::validate`.

### Fixed

- The catalog memo fingerprint serialized the services configuration's `HashMap`s in iteration order, which differs between two loads of the same files, so every configuration reload missed the memo and rebuilt the catalog. It now serializes with sorted keys, through the same helper as the inventory fingerprint.

### Added

- `inventory::configured_inventory_fingerprint` hashes what a configured-inventory refresh observes, with the services configuration serialized in sorted key order so two loads of the same files agree.
- The managed orchestration left without a caller when the HTTP admin surface went is removed: the `managed::operations` module (`ApiOperation`, `ApiOperationClaim`, `begin_api_operation`, `api_operation`, `checkpoint_api_input`, `api_input`, `finish_api_operation`, `fail_api_operation`, `import_api_capture`); Git dependency verification (`GitVerificationService`, `GitTreeReader`, `NativeGitTreeReader`, `GitTreeRead`, `GitContentVerification`, `GitSourceBinding`, `verify_git_dependencies`, `verify_git_content`, `bind_git_verification_source`, `git_verification`, `verified_git_manifest`, `require_verified_git_content`); baseline preparation (`InventoryService::prepare_baselines`, `BaselinePreparation`, `BaselineCapture`, `inventory_capture`); the unread inventory readers `inventory_membership`, `inventory_coverage_at`, `inventory_git_binding` with `ObservedMembership`, `InventoryCoverage`, `InventoryGitBinding`; `reconcile_inventory_operation`; `sync_git_source` (use `sync_git_source_with_credential`); `snapshot_provenance`; `publication_history_page` (use `list_publication_history`).
- Configured inventory capture handles skills only, the one kind `publish_latest` captures; the inline agent and MCP capture branches are gone.
- `managed_api_operations`, `managed_consumer_invocation_evidence`, `managed_consumer_attribution_projection` and `managed_consumer_attribution_history` are no longer created by core. Migration `016` drops them with the never-read `managed_git_verifications`, `managed_dependency_verifications`, `managed_resource_git_bindings` and `managed_inventory_captures`.

## [0.59.0] - 2026-09-22

### Fixed

- Migration `014` re-judges stored receipt evidence by the plain-file mode rule: a file that is not meant to be executable has no POSIX mode to satisfy, so a host without mode bits no longer leaves every receipt unverified.

### Removed

- The plane's prefix-duplicate indexes, each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.58.0] - 2026-09-21

### Fixed

- Migration `012_local_tree_roots_follow_current` lifted the `managed_sources_immutable` trigger with `ALTER TABLE … DISABLE TRIGGER`; that trigger is declarative state first shipped in 0.53, so a database last booted on 0.52.0 failed every upgrade at `trigger "managed_sources_immutable" … does not exist`. The slot is tombstoned and the rewrite moved to `013_local_tree_roots_follow_current`, which lifts the trigger only where it exists.

## [0.56.0] - 2026-09-18

### Added

- `MarketplaceCache` memoises one resolved catalogue per user: `ResolvedCatalog { catalog, candidate, bundles }` under `ResolvedKey { catalog: [u8; 32], user, managed_stamp }` (`RESOLVED_CAPACITY` 16 entries, `RESOLVED_TTL` 60 s); `catalog_with_fingerprint`, `resolved` / `resolved_at`, `store_resolved` / `store_resolved_at`, `resolved_len`. `BundleMap`, `ResolvedCatalog`, `ResolvedKey`, `RESOLVED_CAPACITY`, `RESOLVED_TTL` are re-exported from the crate root. `MarketplaceCache::first_sighting(kind, id)` is the warn-once set the manifest scoping uses.
- `ManagedRepository::list_skill_resolutions(owner)` (every managed skill of a principal joined to its publication selection in one query; row type `SkillResolutionRow`), `managed_catalog_stamp(owner, consumer)` (one-query digest of the managed tables the overlay reads), `revoked_skill_keys` and `get_revision_bundles` (published revision closures in two queries).

### Changed

- `CatalogContent::with_managed_skills` / `with_organization_skills` resolve the managed overlay through the batched queries — ≤ 5 round-trips where 67 skills cost ~800 — and admit a published skill through the same `managed_skill_from_bundle` the per-key `ManagedResourceResolver` uses.
- `manifest::scoping` logs each "skill/artifact not selected by any enabled plugin" and "plugin selects a missing skill/artifact" warning once per (kind, id) per cache and at `debug` thereafter; the set is owned by the `MarketplaceCache` on the `AssembleRequest`, not by the process.

### Fixed

- `catalog::load_managed_mcp_servers` publishes a server declared with a `connector:` block through the gateway (`{base}/api/v1/mcp/{name}/mcp`), as it already did for `external_auth`; the raw upstream endpoint was published, so the bridge sent the gateway JWT straight to the provider and every tool call failed 401.

## [0.55.0] - 2026-09-17

### Fixed

- A `local_tree` source captured while bundle sources were composed recorded the hash-keyed composed directory, which rotates on every import; every configured resource on that source then failed capture and `publish_latest` blocked them all while plugin manifests advanced. The binding records the root as configured (the cache's `current` link under composition, the profile path otherwise) and matches the active root by path, resolved directory or base tree (`inventory::configured_files`); migration `012_local_tree_roots_follow_current` repoints existing bindings, lifting the `managed_sources_immutable` trigger for that one rewrite.

## [0.54.0] - 2026-09-16

### Added

- Inventory generations move only when an entry record changes; `managed_inventory_state.sources` and `managed_inventory_observations.sources` (migration `010_inventory_sources`) record the composed hash, base tree hash and pinned bundle digests behind each generation (`inventory::publish_provenance`). Publications record `composed_hash`, `bundle_content_hash` and `inventory_generation` in their review evidence. `inventory::catalog::resolve_services_root` accepts the loader's composed-root link as the inventory root. `MarketplaceView` carries `allowCrossMarketplaceDependenciesOn`.

### Fixed

- A reviewed publication whose comparison evidence names `inventory_refresh` as its source is a conflict: only the inventory-sync admission may claim the configured tree as its reviewer.
- Installation receipts decode `consumer_evidence` and the consumer identity columns; the legacy `client_evidence` column is read leniently so a stored `{}` no longer fails the publication listing, and a value that does not decode is logged.

### Removed

- **Breaking:** the evaluation attestation seam is gone: `managed::evaluation` (`admit_improvement`, `attest_evaluation`, `EvaluationAttestation`), the `managed_evaluation_attestations` table and `managed_publication_reviews.experiment_id` (migration `011_drop_evaluation`, which also drops every `eval_*` table with CASCADE, deletes the engine's `live_evaluation`/`suggestion`/`judge` invocation attributions and `approval_decision` operation records, and removes the extension's `extension_migrations` rows). `ComparisonEvidence` is the flattened `recorded` map alone; `PublicationAdmission::Attested` is `Reviewed`; `TrafficClass` is `Production | Fixture`. `ManagedRepository` no longer implements `ManagedRevisionOwnership`.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `CatalogContent::load_cached` and `plugin_bundles_cached` are replaced by `MarketplaceCache::{catalog, bundles}`, an owned fingerprint-keyed memo held by the application context; the process-wide caches are gone. Migrate by building one `MarketplaceCache` per context and calling it where the free functions were used.
- **Breaking:** `ManifestService::{assemble_candidate, assemble_candidate_traced, assemble_candidate_from_catalog}` and `catalog::load_plugins` take an `AssembleRequest { services, services_root, filter, user_id, cache }`. Migrate by building the request struct at the call site.
- **Breaking:** `ManagedRepository::new(&DbPool) -> Result<Self, ManagedError>` builds on the application write pool (`ManagedError::Pool` when it is unavailable). Migrate by passing the `DbPool` instead of a `PgPool`.
- **Breaking:** `list_resources` / `list_revisions` return `Page<T> { items, has_more }` with `PAGE_SIZE = 50` items; `ResourceSummary::kind` is a `ResourceKind` and `RevisionSummary::created_at` a `DateTime<Utc>`. The unused `list_resources_for_key` is removed.
- **Breaking:** managed records carry typed statuses and identifiers: `DistributionStatus::status: DistributionState`, `InvocationAttribution::status: AttributionStatus`, `WithdrawalProposal::status: WithdrawalStatus` (with typed `id`, `resource_id`, `snapshot_id`, `decided_by`), `ReconciliationRecord::status: ReconciliationStatus`, `ReconciliationConflict` digests as `AssetDigest`, `DistributionClaim::{outbox_id: EventOutboxId, payload: PublicationDecision}`, receipt and attribution `installation_id: ConsumerInstallationId` / `invocation_id: ResourceInvocationId`. Migrate by matching on the enums and constructing the identifiers.
- **Breaking:** `PublicationRequest::comparison_evidence` and `PublicationHistoryEntry::comparison_evidence` are a `ComparisonEvidence { experiment_id, recorded }`; `InstallationReceiptRequest::client_evidence` and `InvocationAttributionRequest::authenticated_evidence` are a `ClientEvidence { session_id, owner_id, recorded }` whose owner must match the authenticated owner. The JSON wire shape is unchanged (the extra keys flatten into `recorded`).

### Added

- `bundle`: a plugin's root `package.json` and the lockfile Claude Code would pick are shipped as bundle files, and `plugin.json` carries `dependencies` from the plugin config. `import`: `plugin.json` `dependencies`, `marketplace.json` `allowCrossMarketplaceDependenciesOn` and the marketplace sidecar's `external_marketplaces` round-trip into the services tree; Node package files are copied beside the plugin config; `ImportWarning::NodePackageWithoutLockfile` reports a `package.json` no host would install. `manifest`: `ManifestMarketplace` carries the allowlist and external marketplaces.
- `managed::consumer`: device-authenticated consumer evidence — administrator-issued device credentials stored as a SHA-256 digest and replaced on reissue (`credentials`), installation receipts compared file-by-file against the retained publication bundle with identical retries acknowledged (`receipts`), session bindings and immutable invocation evidence with a versioned, correctable resource-attribution projection (`sessions`, `attribution`), deterministic host installation plans derived from the exact retained publication (`plan`), and receipt / binding / invocation status reads. Migration 004 (`managed_consumer_credentials`, `managed_consumer_grants`, `managed_consumer_session_bindings`, `managed_consumer_invocation_evidence`, `managed_invocation_attributions`).
- `managed::organization_resolver`: explicit organisation authority with consumer-scoped grants — a filtered managed publication with the requested canonical identity and an enabled host is eligible, a successful catalog authorisation retains a grant, and an administrative revocation is never reset by later catalog reads.
- `managed::source_verification*`: complete server-side Git verification of immutable dependency closures over HTTPS with source-scoped bearer credentials (cleared environment and credential helpers, no redirects or submodule recursion, 60 s subprocess / 120 s aggregate deadlines, 8 MiB output, 256 files / 8 MiB retained trees, 64 MiB temporary storage, private temp dirs, reaped process groups); cycles, missing or extra revisions, incorrect bindings and nested Git metadata prevent attestation; immutable administrative source bindings for local-authored roots; retained `DependencyVerificationManifest`s (`DependencyVerificationId`). Migrations 003 (`managed_evaluation_attestations`, `managed_git_verifications`) and 005 (`managed_dependency_verifications`, `managed_resource_git_bindings`).
- `managed::evaluation`: publication attestations produced by application-level evaluation and source verification; repository publication verifies the retained binding. `managed::publication_history`: retained review history and distribution evidence.
- `inventory` module: canonical configured-and-managed inventory with explicit adoption and observed membership, retained baselines and captures, Git bindings, reconciliation conflicts and per-host installation coverage (`InventoryEntryId`). Migrations 006 (`managed_inventory_*`) and 007 (`managed_installation_coverage*`). Explicit binding candidates are bounded by owner and key.
- `managed::operations`: durable fenced administrative operations that retain typed input checkpoints (`managed_api_operations`, migration 008) — credential issuance and inventory capture are addressed by `Idempotency-Key`.
- `ManagedRepository` implements `systemprompt_traits::ManagedRevisionOwnership`, the owner-scoped revision → resource lookup other domains verify against.
- Migration 009 adds `managed_publication_reviews.experiment_id`; an improvement review persists the attested experiment in that column and history reads it back from there.

### Changed

- Git verification compares the imported tree with the retained revision through `RevisionFiles::same_content`.

- `managed::{RevisionBundle, RevisionManifest, FileEntry, DependencyRef, AssetDigest, AssetFile, RevisionFiles}` are re-exports of `systemprompt_models::managed`; `ManagedError` implements `From<RevisionBundleError>` so `?` on bundle verification keeps returning the same variants (`Invalid`, `Integrity`, `Unavailable`).
- Organisation publications enforce consumer grants; delivery identity is fenced and reconciliation state retained; managed skills resolve for the requesting user; Git credentials are redacted in diagnostic request types; the fetched commit is resolved with `git rev-list --max-count=1 FETCH_HEAD`. Host aliases keep `codex-cli`/`codex` and `opencode`/`open-code` compatible; the retained resource owner supplies grant ownership.
- The six-argument inventory, capture, verification and binding signatures are grouped behind `BaselineScope`, `GitCaptureRequest`, `GitTreeRead` and `GitSourceBinding`; `catalog/content.rs` is `catalog/content/mod.rs` with `managed.rs` beside it; `managed/assets.rs` and `managed/manifest.rs` are gone (the types live in `systemprompt_models::managed`).
- Plugin script import and consumer attribution correction take `PluginId` / `InvocationAttributionId` instead of raw strings.
- A publication request that names an `experiment_id` on any action other than `publish_improvement` is `Invalid`.

### Fixed

- The importer refuses a `marketplace.json` plugin `source` that escapes the marketplace tree (`..`, absolute or drive-qualified paths) with `MarketplaceError::Import` instead of reading outside it.
- A skill or artifact that fails to build, a skill whose content file is missing, a skill aux file or plugin script that cannot be read, or an artifact record that does not serialise fails the catalogue (`MarketplaceError::Catalog`) instead of being logged and dropped from the signed manifest or bundle.
- A managed MCP server declared without `tool_policy` is withheld from the signed bridge manifest instead of being published as allow-all; startup validation reports `mcp_servers.<name>.tool_policy` for it.
- Every table the extension creates is declared by its own `SchemaDefinition` (one schema file per table), so `infra db doctor` no longer reports the managed tables as undeclared.

## [0.52.0] - 2026-09-14

### Added

- Managed authoring stores owner-scoped sources, exact snapshots, immutable binary assets and resource revisions. Bounded authoring capture rejects symlinks and changing trees; imports are idempotent and never activate a revision. Text candidates inherit supporting assets and dependencies, and same-resource comparisons report exact file and metadata changes. Runtime publication remains a separate integration boundary.
- Managed publication records immutable reviews and generation history, advances the owner-scoped selection atomically with a distribution outbox event, and exposes explicit never-adopted, published and withdrawn resolution. Publication downloads remain pinned to the bundle digest and generation advertised to a client.
- `ManagedResourcesExtension` registers the `managed.sql` schema and its migrations through `build.rs` / `extension_migrations!()`.
- `ManagedResourceResolver` implements `ManagedSkillResolver`; `CatalogContent::with_managed_skills(repository, owner)` overlays published managed skills on the disk catalogue and withholds the disk copy of a managed key that is not published (never adopted or withdrawn) instead of failing the catalogue. Managed revision files travel on `BundleContent::managed_files`, so a managed skill's aux files come from its revision; `SkillEntry.file_path` for a managed skill is the locator `managed://<id>@<bundle digest>`.
- Source sync (`SourceSyncService`) polls git and managed sources through `validate_outbound_url`, records three-way reconciliation with explicit conflicts, and proposes withdrawals; installation receipts and invocation attributions are recorded per distribution. Migration `002_managed_resolution.sql` scopes resource keys per owner and retains every snapshot observation.
- `MarketplaceError::Managed(ManagedError)` maps to 404 (`Unavailable`), 400 (`Invalid`), 409 (`Conflict`) and 500 elsewhere.

### Removed

- `PublicationHistoryEntry.approved` — it was always `true`; a publication row is by definition a reviewed one.

## [0.51.0] - 2026-09-11

### Changed

- `catalog::mcp` projects `McpDeployment.tool_policy` onto the manifest's `ManagedMcpServer.tool_policy` as a single `*` entry, `allow` when the deployment YAML sets nothing. A managed server is one the operator provisioned and the governance chain already judges every call, so a bridge-managed client no longer prompts per tool unless `services/mcp/<id>.yaml` sets `tool_policy: prompt|deny`.

## [0.50.0] - 2026-09-10

### Added

- `import_anthropic_tree` reads a repository authored in Claude Code's `.claude-plugin` format — `marketplace.json`, one `plugin.json` per plugin, `SKILL.md`, `rules/*.md`, `hooks/hooks.json` — and writes the services tree the loader discovers. Everything the Anthropic manifests already state is derived; everything they cannot express comes from two optional `.claude-plugin/systemprompt.yaml` sidecars that reject any key naming a derived fact, so no field has two authors. `ImportOptions.strict` turns each partial translation into an error and `dry_run` computes the same `ImportReport` while writing nothing. The source repository is never modified and stays installable by Claude Code.
- Rules are a marketplace component. `catalog::load_rules` reads `rules/<id>/config.yaml` plus the markdown it names into a signed `systemprompt_models::bridge::manifest::RuleEntry` carrying the trimmed text's SHA-256, `PluginConfig.rules` selects them per plugin, and `bundle::rules` lays the selected rules out as `rules/<kebab-id>.md` with `name`/`description` frontmatter, filtered by the rule's `hosts`. A rule id must equal its directory name and its content file must exist; either fault fails the load rather than signing empty instructions. `MarketplaceCandidate::prune_orphaned_rules` drops a rule whose every shipping plugin was filtered out, the trace records it under `TraceKind::Rule`, and both the catalogue and bundle fingerprints cover rules so an edited rule invalidates the cache.
- The sidecars accept `title`, the human display name a marketplace or plugin shows in the dashboard and bridge, and a `SKILL.md` may carry `title` and `display_category` beside Claude Code's slug `name`. Anthropic's `name` is the id, so without these a round trip through the importer replaced every display name with its id.
- The importer writes `rules/<name>/` from `rules/*.md` at the repository root and inside each plugin, normalising a hyphenated file stem to the `snake_case` rule id so `my-rule.md` and `my_rule.md` are one rule and the duplicate check sees both.

### Changed

- `BundleContent` gains a `rules` field.

### Fixed

- A marketplace-only import (no `systemprompt/` base tree) no longer writes a root `config/config.yaml`. The generated file made the bundle claim the `config` directory, which only the platform bundle may own, so `services validate --base` and boot-time composition refused every such tree.
- Skill directory names are read as `snake_case` on import. A bundle this crate generates names skill directories in `kebab-case`, which the loader refuses as a skill id, so a generated bundle could not be imported back.

## [0.48.0] - 2026-09-08

### Added

- `ManifestService::assemble_candidate_from_catalog` assembles a candidate from a `CatalogContent` the caller already holds, so a caller that loads the catalogue once can reuse it across users instead of re-reading the services tree per request.

### Changed

- `CatalogContent` is `Clone`.

## [0.47.0] - 2026-09-06

### Added

- `MarketplaceCandidate.marketplaces` seeds one `ManifestMarketplace` per enabled marketplace from the same plugin selection `MarketplaceMembership` reads. `EntryKeepSets.marketplaces` and `keep_sets` resolve each marketplace's own rules as a root of the cascade, so `retain_entries` drops a marketplace denied at its own level even when a plugin it carries survives through another owner. `into_manifest_parts` narrows each listed marketplace to the plugins that survived filtering and drops one left with none, so a client never mirrors an empty host marketplace.
- `MarketplaceMembership` records which enabled marketplaces own each plugin, agent, and MCP server, and rides on `MarketplaceCandidate` in place of the single `marketplace_id`/`access` pair. `keep_sets` turns it into one authz parent chain per owning marketplace, so an entry several marketplaces carry is admitted when any one of them admits the subject and a deny on the entry or its plugin still closes the cascade first.
- `enabled_marketplaces`, `union_include`, and `scope_to_union` scope the catalogue against every enabled marketplace at once. A marketplace with an empty `include:` still means "all", and one such marketplace makes the whole union unbounded.

### Changed

- Manifest assembly unions every enabled marketplace instead of resolving one active marketplace. Two enabled marketplaces without a default selector now assemble rather than failing closed with `NoDefault`; with exactly one enabled, or none, behaviour is unchanged.
- `MarketplaceService` drops `active`, `active_entry`, and `resolve_active` for `enabled`, and `resolve_default` now names only the marketplace the rendered catalogue JSON describes.
- `chain_sources` collects its per-kind owner bands through `member_bands`, and `selected_configs` and `plugin_inclusion_diagnostics` return their values directly instead of an always-`Ok` `Result`. No behaviour change.

## [0.42.0] - 2026-08-31

### Added

- Skill and artifact catalog entries record the plugins that ship them. Ownership is intersected with the plugins that survive access filtering, so a plugin the filter removed is never reported as owning something it no longer grants.

## [0.41.0] - 2026-08-28

### Added

- `MarketplaceCandidate::skill_owners` and `catalog::skill_owners` record which plugins select each skill, alongside the existing `artifact_owners`.
- Plugin bundles ship `artifacts/manifest.json` (the install records without HTML) and `artifacts/<id>.html` (each page verbatim) beside the existing `artifacts/<id>.json`.
- `catalog::validate_artifact_tools` fails the catalogue load when an artifact's `mcp_tools` name an unknown or disabled MCP server.

### Changed

- `keep_sets` cascades each skill's owning plugins ahead of the marketplace, so a plugin's access rules govern every skill and artifact it ships without per-skill rules. A skill selected by several plugins is kept when any owner admits the subject.
- Plugin rules cascade onto skills even when no marketplace is active.

### Removed

- `catalog::selected_skill_ids`. Migrate by `skill_owners(..)?.keys()`.

## [0.40.0] - 2026-08-26

### Added

- Skill configs may declare an optional `hosts:` list (`cowork`, `claude-desktop`, `claude-code`, `codex`). The plugin bundle drops skills targeted at none of the Claude-family hosts; an empty list keeps the everywhere behaviour.

## [0.38.0] - 2026-08-25

### Added

- `MarketplaceCandidate::retain_entries` shrinks the five entry lists to per-kind `EntryKeepSets` allow-lists and prunes artifacts whose owning plugins were all dropped, so filters no longer rebuild the candidate field by field.
- `MarketplaceCandidate::keep_sets` resolves the five entry kinds concurrently through one `EntryKeepSets`, so a filter runs two queries rather than one per entry.

### Changed

- **Breaking:** `MarketplaceCandidate::new` is replaced by `into_manifest_parts() -> (ManifestEntries, FilterContext)`, which splits the wire payload from the filter context by type instead of by convention.
- **Breaking:** `EntryKeepSets` holds typed entry ids instead of `HashSet<String>`, so a kind mismatch fails to compile rather than matching nothing.

## [0.31.0] - 2026-08-18

### Breaking

- **Breaking:** `CanonicalView` and `ManifestService::sign` are removed in favour of `ManifestService::seal`, which canonicalises a `SignedManifest` once and returns the signed `SignedManifestEnvelope`. Migrate by building the full manifest and sealing it.

## [0.30.0] - 2026-08-07

### Breaking

- **Breaking:** `CanonicalView` gains `allow_claude_ai_connectors`, so the instance's connector policy is part of the signed manifest canonical form. A manifest signed without it still verifies — the field defaults off.

## [0.29.0] - 2026-08-05

### Breaking

- **Breaking:** `MarketplaceService::{membership, active_access, member_attribute_floor}` are removed. The attribute floor now lives at `systemprompt_security::authz::member_attribute_floor`, which enforcement sites call directly with the `ServicesConfig`.

## [0.22.0] - 2026-07-21

### Breaking

- `ArtifactEntry.plugin_id` and `DiskArtifactConfig.plugin_id` are removed; a plugin selects its artifacts through `PluginConfig.artifacts`, so one artifact can belong to several plugins. Migrate by deleting `plugin_id:` from each `services/artifacts/<id>/config.yaml` and listing the artifact id under the owning plugin's `artifacts.include`.

### Added

- `selects_artifact` and `artifact_owners` expose plugin-to-artifact selection as the single distribution gate shared by manifest assembly and bundle building.
- Plugin bundles carry their selected artifacts as `artifacts/<id>.json` entries.

### Fixed

- Artifacts whose every owning plugin is filtered out for a user are no longer shipped in that user's manifest; orphan pruning runs after per-user filtering rather than before it.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- `MarketplaceCandidate::new` takes an additional `artifacts: Vec<ArtifactEntry>` argument, and `CatalogContent::into_parts` returns a 4-tuple including the artifact set. Migrate by passing `Vec::new()` / destructuring the extra element where artifacts are not used.

### Added

- `load_artifacts` loads `services/artifacts/<id>/config.yaml` entries into signed `ArtifactEntry` records; an artifact with empty HTML content or no `mcp_tools` is dropped with a warning.
- Manifest assembly scopes artifacts by the marketplace `artifacts` include list and drops artifacts whose owning plugin did not survive plugin selection.

## [0.18.0] - 2026-07-01

### Changed

- The bridge manifest emits the gateway MCP URL (`{base}/api/v1/mcp/{name}/mcp`) for an external server that declares an `external_auth` accessor, instead of the provider's raw endpoint, so the provider URL and per-user token stay server-side. An external server without an accessor keeps its raw endpoint.

## [0.17.0] - 2026-06-24

### Fixed

- A plugin that references a managed MCP server which is defined but `enabled: false` no longer logs a spurious "unknown server" warning during bundle assembly. The disabled server is quietly omitted from the plugin's `.mcp.json` (at `debug`) and reappears when re-enabled; a reference to a server not defined at all still warns.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

All notable changes to `systemprompt-marketplace` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.13.1] - 2026-06-01

### Changed

- The crate owns the plugin-bundle contract: `bundle::build_plugin_bundle` assembles a plugin from a `PluginConfig` and the resolved catalogue, and both the manifest (`load_plugins`) and the plugin-file byte route build from that one source so their hashes and served bytes cannot drift. A spec whose references resolve to no content is skipped rather than emitting an empty, malformed entry.
- `MarketplaceService` resolves the active marketplace solely from `settings.default_marketplace_id` (or the single configured marketplace); the implicit `"default"`-id fallback is removed and `resolve_default` / `active` share one selector.

## [0.13.0] - 2026-05-28

### Changed

- Workspace version bump; no API changes in this crate.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Changed
- Workspace version alignment; no consumer-facing API change beyond inherited typed-identifier and rustdoc standards work.

## [0.9.2] - 2026-05-14

### Changed
- Documented the inventory-based filter registration flow on `MarketplaceFilterRegistration` and the `register_marketplace_filter!` macro.

## [0.9.1] - 2026-05-12

### Added
- `HookEntry` field on `MarketplaceCandidate` so hooks participate in per-user filtering alongside plugins, skills, agents, and managed MCP servers.

## [0.9.0] - 2026-05-11

### Added
- Initial release of `systemprompt-marketplace`.
- `MarketplaceFilter` async trait that the bridge manifest handler invokes before signing the canonical view.
- `MarketplaceCandidate` bundle of plugins, skills, agents, and managed MCP servers passed to each filter.
- `AllowAllFilter` passthrough default for deployments without an ACL backend.
- `MarketplaceFilterError` with `Backend`, `UnknownUser`, and `Policy` variants.
- `MarketplaceFilterRegistration` inventory slot and `register_marketplace_filter!` macro for compile-time extension wiring with priority ordering.
