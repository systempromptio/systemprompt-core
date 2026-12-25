# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.81.0] - 2026-11-12

### Security

- Card front matter is escaped.

## [0.73.0] - 2026-10-25

### Changed

- The ready snapshot parses frontmatter through the ingestion parser.
- The content owner reassignment is declared through `systemprompt_database::owner_reassignment!` and runs in one transaction.

## [0.63.0] - 2026-10-07

### Breaking

- `ContentRepository::get_popular_content_ids` is removed; the ranking is `ContentAnalyticsRepository::popular_content_ids` over the analytics report views.
- Lookups are renamed by return type: `ContentRepository::{get_by_id, get_by_slug, get_by_source_and_slug, find_sources_by_slug}` become `find_by_id`, `find_by_slug`, `find_by_source_and_slug` and `list_sources_by_slug`, and `get_link_by_short_code`, `get_link_by_id`, `get_link_performance` and `get_campaign_performance` on `LinkRepository`, `LinkGenerationService`, `LinkAnalyticsRepository` and `LinkAnalyticsService` take the `find_` prefix.
- Providers read host handles through the typed `Dependencies` map (`ctx.get::<T>()?`) instead of the removed `db_pool::<T>()`/`app_context::<T>()` accessors.
- `ContentError::Service` is removed (never produced). Content links and lane identifiers are typed; manifest types are imported from `systemprompt-manifest`.

### Added

- `OwnerReassignment` over `link_clicks`, so an account merge moves the content rows in this crate's own transaction.

### Changed

- Per-file ingestion inputs are bundled into one struct, list-card fields are deserialised into typed structs instead of walking `serde_json::Value`, and domain errors carry their sources.

### Fixed

- Ingestion reads markdown and file metadata through `tokio::fs` instead of blocking the async runtime.

## [0.60.0] - 2026-09-23

### Removed

- Migration `005_retire_reporting_capture` drops the reporting capture triggers and `reporting_source_*` views on `markdown_content` (with `lock_content_reporting_sources`); `reporting_capture.sql` and `reporting_privacy.sql` leave the declarative schema.

## [0.59.0] - 2026-09-22

### Changed

- `reporting_capture` runs once per statement over transition tables rather than once per row.

### Removed

- Four prefix-duplicate indexes on `campaign_links`, `content_performance_metrics`, `link_clicks` and `markdown_categories` (migration `004_prune_prefix_duplicate_indexes`), each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.53.0] - 2026-09-15

### Added

- `ContentRepository` implements `systemprompt_traits::ContentCatalogStats` (`count_public_pages`), the authoritative public-page count the analytics behavioural classifier reads.
- The extension installs `reporting_capture.sql` and `reporting_privacy.sql`: a `reporting_source_markdown_content` view, a transactional `reporting_capture` trigger on `markdown_content` that publishes `id,slug,title,source_id` to the `analytics_reporting` outbox consumer, and `lock_content_reporting_sources()` for rebuilds. Migration 003 installs the same on an established database.

### Changed

- `ContentProvider` is a native `async fn` trait implementation (no `#[async_trait]`); category filters are typed `CategoryId`s; `AppPaths` comes from `systemprompt_config::paths`; locales use `LocaleCode::english()`; `validate_config` returns `ExtensionConfigError`.

## [0.23.0] - 2026-07-24

### Removed

- The unused link analytics views (migration `002_drop_link_analytics_views`).

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.
- The `ContentProvider` implementation follows the renamed trait methods: `find_content*` (was `get_content*`).

### Changed

- Connection-pool acquisition failures are classified as repository errors rather than surfacing as a generic failure.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

### Fixed

- Frontmatter parsing is line-anchored: the opening and closing `---` must each be a full line, so `---` sequences inside the document body are no longer mistaken for delimiters.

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
- Workspace-aligned release. Front-matter `format!` call sites cleaned up of redundant references; no public API change.

## [0.9.2] - 2026-05-14

### Changed
- Normalize changelog formatting to maintainer style.

## [0.1.18] - 2026-03-27

### Added
- `public` field on `CreateContentParams` and `ContentMetadata` for content visibility control.

### Changed
- Upgrade to Rust 2024 edition.

## [0.1.10] - 2026-02-08

### Added
- `ContentRouting` trait implementation for `ContentConfigValidated`.
- `resolve_slug` method for extracting content slugs from URL patterns.
- `determine_source` method for identifying content sources from paths.

## [0.1.1] - 2026-02-03

### Changed
- Replace `unwrap_or_default` with explicit `map_or_else` patterns in list renderers.

## [0.1.0] - 2026-02-02

### Changed
- First stable release aligning all workspace crates at 0.1.0.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.12] - 2026-01-27

### Added
- Expose `UpdateContentParams` builder methods for CLI edit command integration.

## [0.0.11] - 2026-01-26

### Removed
- `allowed_content_types` parameter from scanner and validation functions.

### Changed
- Simplify content ingestion API by removing content type filtering at scan time.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure.

### Fixed
- Schema validation for VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Implement distributed schema registration so each domain crate owns its SQL schemas via the `Extension` trait.
- Remove centralized module loaders from `systemprompt-loader`.

### Fixed
- Correct `include_str!` paths that pointed outside the crate directory.
- Ensure the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
