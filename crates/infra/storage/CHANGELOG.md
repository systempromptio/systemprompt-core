# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.81.0] - 2026-11-12

### Breaking

- `MetadataServerTokens` and `DEFAULT_METADATA_TOKEN_URL` are removed. Migrate by using `systemprompt_runtime::storage::WorkloadIdentityTokens`.

### Changed

- `LocalFileStorage` refuses paths through symbolic links.

## [0.75.0] - 2026-10-28

### Added

- `FileStorage::store_stream` writes an object from a byte stream: the local backend stages and renames, S3 uses multipart uploads and Cloud Storage resumable sessions, aborting the remote upload when the caller drops the stream.
- The uploads storage path.

## [0.71.0] - 2026-10-21

### Changed

- **Breaking:** a Cloud Storage object's ETag is its quoted generation on both `HEAD` and `GET`.

### Fixed

- S3 and Cloud Storage error bodies are capped at 2 KiB before they reach error text and logs.

## [0.70.0] - 2026-10-18

### Added

- `storage.backend: s3` stores files in an S3-compatible bucket with SigV4 signing.

### Changed

- **Breaking:** `FileStorage::open(id, range)` replaces `retrieve` on every backend and returns metadata with `etag` and a byte stream.

### Fixed

- S3 and GCS downloads are bounded by a read-stall timeout, not a whole-request timeout, so large downloads are no longer cut off after 60 s.

## [0.63.0] - 2026-10-07

### Breaking

- `build_file_storage` takes a `FileStorageBackend` (`Local { root }` or `Gcs { params, tokens, http }`) instead of `(StorageBackend, &Path)`. Migrate `build_file_storage(StorageBackend::Local, root)` to `build_file_storage(FileStorageBackend::Local { root: root.to_path_buf() })`.

### Added

- `GcsFileStorage`: a `FileStorage` over the Cloud Storage JSON API (media upload, media download, delete, object metadata), with objects named `{prefix}/{id}` and the same id validation as the local backend. Authentication is an injected `GcsTokenSource`; `MetadataServerTokens` mints workload-identity tokens from the GCE metadata server, cached and refreshed ahead of expiry by a single in-flight request.

### Fixed

- A storage backend failure keeps the `io::Error` as its source.
- `probe_shared_mount` no longer leaks a marker per process when the instance id is random (a local profile with no `instance_id` and no `HOSTNAME`). The process removes its own marker after the read-back check, and markers left by earlier random-id processes are pruned instead of being reported as sibling replicas, which made every local boot warn that `storage.shared` was wrong.

## [0.53.0] - 2026-09-15

### Fixed

- `LocalFileStorage::store` writes to a per-process staging file and renames it into place, so a reader on another replica of a shared mount never sees a truncated file.

## [0.44.0] - 2026-09-02

### Added

- New crate. A `FileStorage` implementation over a configurable root, plus a boot-time probe that writes a per-instance marker and warns when the profile's `shared` flag disagrees with what it finds on disk. Uploads and generated images go through the trait, so a shared mount works unchanged and an object-store backend has a seam to land in.

## 0.43.0

- Initial release: `LocalFileStorage`, `build_file_storage`, and
  `probe_shared_mount`.
