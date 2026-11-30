# Changelog

## Unreleased

### Added

- `ManagedConfig` (`default_instance`, `pinned_manifest_key`, `other_instances_allowed`) on `SignInOptions.managed`, enforced by the core: the default instance is reported as `SignInSnapshot.default_instance`, the app is locked to it when other instances are not allowed, and a pinned manifest key is written to the key pins before discovery and is the only key ever pinned for that instance.
- `MobileError::ManagedConfigurationInvalid { fault: ManagedConfigFault }` for a lock or a key with no default instance, and a key that does not read.
- The README lists the documents, history and inbox actions the Rune screens draw: folders, the document body, resolving and reopening comments, the history's agent filter and marks in flight.

### Changed

- `SignInOptions.locked_instance` is replaced by `SignInOptions.managed`; a lock is `ManagedConfig { default_instance, other_instances_allowed: false, .. }`. The locked address is reported without its trailing slash, as sign-in keys an instance.
