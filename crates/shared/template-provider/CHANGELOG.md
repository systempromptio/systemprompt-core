# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.63.0] - 2026-10-07

### Changed

- `DynPagePrerenderer` is re-exported from `systemprompt-provider-contracts` instead of being defined here; the type is unchanged.

## [0.53.0] - 2026-09-15

### Changed

- The optional `tokio` dependency enables only `fs` and `sync` instead of inheriting the workspace feature set.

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

### Changed

- Workspace version bump; no API changes in this crate.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Changed
- Workspace-aligned release. Template provider trait surface unchanged.

## [0.9.2] - 2026-05-14

### Changed
- Normalized changelog formatting to maintainer style.

## [0.1.0] - 2026-02-02

### Changed
- First stable release milestone aligning all workspace crates at 0.1.0.

## [0.0.13] - 2026-01-27

### Changed
- Bumped version for workspace consistency.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure.

### Fixed
- Schema validation for VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Adopted distributed schema registration so each domain crate owns its SQL schemas via the `Extension` trait.
- Removed centralized module loaders from `systemprompt-loader`.

### Fixed
- Corrected `include_str!` paths that pointed outside the crate directory.
- Ensured the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
