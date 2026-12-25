# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.90.0] - 2026-12-17

### Breaking

- `UserRateLimitBucketRepository::hit` is replaced by `add_hits(&[RateLimitHits])`, which adds several buckets' hits in one statement and returns each bucket's total. Migrate a single increment to a one-element slice with `hits: 1`.

## [0.89.0] - 2026-12-16

### Breaking

- `UserApiKey` and `CreateApiKeyParams` gain `issued_by`. Migrate a struct literal by adding the field (`None` for a self-issued key).

### Added

- An administrator binds a caller purpose admitted by `security.api_keys.issuable_purposes` to a service account's API key (`ApiKeyService::issue_for_admin`, `ensure_for_admin`); the key records its issuer in `issued_by`.

### Fixed

- Migration slot 035 is recorded as spent with a tombstone.

## [0.86.0] - 2026-11-23

### Added

- `UserRepository::is_device_key_active`: whether a device key is unrevoked and unexpired.

## [0.84.0] - 2026-11-20

### Fixed

- `UserRepository::search_active_by_prefix` matches word by word: the query splits on whitespace into at most four words, each of which must start a word of `display_name`, `name`, `email`, `full_name` or `id` (`.`, `-`, `_` and `@` separate words), in any order. Case and the common Latin accents are ignored on both sides. An empty query still matches every active user.

## [0.81.0] - 2026-11-12

### Breaking

- Every federated sign-in resolves through `resolve_federated` under one link policy, and `UserError` gains `FederatedRefused`. Migrate by adding the match arm.
- A verified-email clash is refused unless the issuer's `link.link_by_email` is `true`, and linked accounts no longer receive IdP roles. Migrate by setting `link: { link_by_email: true }` where silent email linking was relied on.

## [0.76.0] - 2026-10-29

### Added

- `UserRepository::is_active_with_role`, and a GIN index on `users.roles`.

### Fixed

- Concurrent first token exchanges for one federated principal link a single account; the second waits on a transaction-scoped lock and finds the first's link.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `IssueApiKeyParams`, `CreateApiKeyParams` and `UserApiKey` gain `kind: ApiKeyKind` (migration `031_api_key_kind`). Migrate struct literals with `kind: ApiKeyKind::User`.
- **Breaking:** `UserError` gains `AccountKindMismatch`. Migrate by adding an arm (or a wildcard) to exhaustive matches.

### Added

- Users record their declared source (migration `030_users_declared_source`) for the `identity` config plane.
- `UserRepository::search_active_by_prefix`, `list_active_roles` and `list_active_ids_with_role`.

## [0.73.0] - 2026-10-25

### Added

- `api_key_sessions` binds each API key to the gateway session minted for it (migration `029_api_key_sessions`): one new empty table whose only foreign key is to `user_api_keys`, so it locks `user_api_keys` for milliseconds and touches neither `user_sessions` nor `ai_requests`.
- `UserRepository::find_api_key_session` and `UserRepository::set_api_key_session`.

## [0.71.0] - 2026-10-21

### Added

- `UserService::find_by_reference_any_status` resolves an id, email or name across every status, archived accounts included.

### Changed

- Governance types are imported from `systemprompt-governance`.

## [0.70.0] - 2026-10-18

### Added

- `ApiKeyLifetime` caps personal access tokens at `security.api_keys.max_lifetime_days`; a key without an expiry gets the cap and a longer expiry is refused.

### Changed

- **Breaking:** `ApiKeyService::new` takes an `ApiKeyLifetime`.
- **Breaking:** `UserRepository::insert_service_account` is replaced by the idempotent `ensure_service_account`.

### Fixed

- Existing keys older than the lifetime ceiling are refused.

## [0.67.0] - 2026-10-13

### Added

- Migration `025_sso_login_events.sql` and the `sso_login_events` table; `PostgresAuthEventSink` (`services::sso_events`) records every SSO success and refusal through the `sso_login_events` repository.
- `UserProvider::find_federated` and `link_federated` on the user provider; `repository::federated_identity` adds `find_federated`, `link_federated` and `find_or_create_federated`.

### Changed

- `PostgresAuthEventSink::new(repo)` takes the login-events repository and is `const`. Login events carry a typed `SessionId`.

## [0.66.0] - 2026-10-13

### Added

- **Stored bot type.** `user_sessions.bot_type` holds the user-agent bot taxonomy label (`session_bot_type`, schema `session_bot_type.sql`), stamped by statement triggers when a session is inserted or a classification flag changes; `v_bot_sessions` reads the column instead of re-deriving the label per row. Migration 023 adds the column and queues existing bot sessions for `refresh_session_bot_type`, drained by the `session_bot_type_rollup` job.

## [0.65.0] - 2026-10-09

### Changed

- `ApiKeyService::verify` updates `user_api_keys.last_used_at` only when the stored value is NULL or at least 60 s old.

## [0.64.0] - 2026-10-08

### Added

- Archive instead of delete (NFR-5.2): migration `022_user_archive` adds `archived_at`, `archived_by`, `archive_reason` and `legal_hold` to `users`. `UserService::archive` sets status `deleted`, stamps the archive and revokes the user's sessions, API keys and device certificates in one transaction; `restore` reverses it inside a window; `set_legal_hold`, `find_archive_state`, `list_purgeable_archives` and `purge_expired_archives`. `UserService::purge` is the guarded physical delete (refuses a user that is not archived, `UserError::NotArchived`, or is under hold, `UserError::LegalHold`); `UserError::RestoreRefused` covers a restore past the window.

### Changed

- `bulk_delete` archives: it stamps `archived_at` and revokes credentials alongside the `deleted` status.

## [0.63.0] - 2026-10-07

### Breaking

- `IssueApiKeyParams` and `CreateApiKeyParams` gain `limits: &ApiKeyLimits` and `scopes: &[ScopeBinding]`, and `UserApiKey` gains `limits` and `scopes` and no longer derives `sqlx::FromRow`; a struct literal must name them (`&ApiKeyLimits::default()` and `&[]` keep the old behaviour).
- `UserRepository::merge_users` is removed. `UserService::merge_users` (and `promote_anonymous`) runs every injected `OwnerReassignment` and then `UserRepository::complete_merge`. A `UserService` built without `with_owner_reassignments` refuses with `UserError::MergeUnavailable`; a failed reassignment returns `UserError::OwnerReassignment { domain, source }`; a self-merge or missing source/target is `Validation`/`NotFound`.
- `UserRepository::find_by_role` and `UserService::find_by_role` are renamed `list_by_role`.
- `systemprompt_users::sessions` is private; import `systemprompt_users::{SessionRepository, UsersAiSessionProvider}`. `BannedIp::associated_session_ids` is `Option<Vec<SessionId>>`.
- `UserError::Pool` is removed (never produced). The provider traits are implemented as native async; providers read host handles through the typed `Dependencies` map. `UserId` is a checked opaque id, not a UUID.

### Added

- Per-key limits and scope bindings: migration `021_user_api_key_limits` adds the model allowlist, budget, request-ceiling and window columns, the `user_api_keys_window_required` CHECK and the `user_api_key_scopes` table. New type `ApiKeyLimits`.

### Changed

- Account merges no longer write other crates' tables; each owning crate moves its own rows and the source user is deleted only after all succeed, so a failed merge can be re-run.
- Session SQL lives in a repository module; merge and bulk operations are their own service modules.
- Purge sweeps only the payloads the purged user's rows referenced.

### Fixed

- `get_activity` reports `message_count` and task counts from the user's own `user_sessions` counters instead of 0 and the agent domain's `agent_tasks`.
- Anonymous fingerprint session reuse returns only a session owned by an anonymous user.
- A new federated user again takes the roles the identity provider asserts (falling back to `user`).

## [0.60.0] - 2026-09-23

### Breaking

- **Breaking (SQL):** `public.expire_reporting_sessions(timestamptz)` is replaced by `public.expire_user_sessions(timestamptz)`, the same session expiry without the projection locks. `begin_user_privacy`, `finish_user_privacy`, `lock_user_deletion_for_retention`, `lock_users_reporting_sources`, `reporting_user_is_retained` and `reporting_session_is_retained` are dropped (migration `020_retire_reporting_privacy`), and user mutations no longer call them.
- **Breaking:** `SessionRepository::update_activity` is removed along with the `SessionStore` trait method; use `increment_request_count`, which stamps the same columns.

### Changed

- User deletion purges every `event_outbox` row of the user; the `channel <> 'reporting'` exclusion guarded facts no consumer reads any more.

## [0.59.0] - 2026-09-22

### Breaking

- **Breaking:** `UserSessionRow` is removed. `UserSession` derives `FromRow` and the three session queries select into it directly; the two types had the same eight fields and a `From` that copied each across. Callers name `UserSession`.

### Added

- `SessionStore::increment_ai_usage` is reached from the gateway through the new `AppContext::session_store()`, so `ai_request_count`, `total_tokens_used` and `total_ai_cost_microdollars` are maintained instead of sitting at their defaults on every session that ran inference.

### Fixed

- Migration `019` unflags the sessions `ghost_session_cleanup` marked as behavioural bots for having no page views — a bridge, API or MCP session has none by construction. On one restore it clears 1,199 rows (1,068 bridge, 129 oauth, 2 api) and leaves the 32 genuinely web ghost sessions flagged.

### Removed

- The plane's prefix-duplicate indexes, including `idx_users_email`, each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** `UserRepository::delete` and `UserService::delete` return `Vec<PurgeCount>` (rows removed per table). `user_sessions.user_id` is `ON DELETE CASCADE` instead of `SET NULL` (migration `016_user_sessions_cascade`).

### Added

- `UserRepository::purge_preview(&UserId)` counts what `delete` would remove without deleting. `repository::user::purge` walks the `systemprompt_extension::purge` inventory (`user_purge_tables!`) so every crate's user-keyed table without a foreign key is cleared inside the privacy transaction.

## [0.53.0] - 2026-09-15

### Added

- `UsersAiSessionProvider::find_live_session` (the `AiSessionProvider` seam) reports a session's owner only while it is neither revoked nor expired.
- `UserRepository::missing_ids(&[UserId])` — which of the given ids no user carries; the scheduler's log-orphan sweep composes it with the logging repository.
- `UsersRoleDirectory` implements the security crate's `RoleDirectory` over `users.roles` and is registered at link time for authz ingestion's inert-rule report.
- `sessions` module: `SessionRepository` (the authoritative session persistence moved from analytics — creation, revocation, lifecycle, usage counters, behavioural, fingerprint and geo queries, `cleanup_inactive`, `migrate_user_sessions`) implements the shared `SessionStore` / `SessionProvider` contracts; `UsersAiSessionProvider` serves the AI domain.
- SQL device-eligibility interface `active_device_identity(device)` and `active_devices_for_consumer(consumer)` over `user_device_certs` (migration 012), the retention barrier `lock_user_deletion_for_retention()` (013) and the reporting-privacy delivery functions `begin_user_privacy()` / `finish_user_privacy()` (014–015); `UserRepository::merge` runs them so a merge waits for pending reporting evidence and delivers it atomically before identity moves.
- The extension installs `reporting_capture.sql` (a `reporting_source_users` / `reporting_source_user_sessions` views and the transactional capture trigger on `users`) and declares a dependency on `events`.

### Changed

- `SessionRepository::find_active_by_id` (and the `SessionStore` / `SessionProvider` active-session lookups over it) no longer reports a session whose `expires_at` has passed.
- `SessionRepository::find_reusable_fingerprint` and `fingerprint_session_ids` answer typed `SessionId`s through compile-time checked queries.

## [0.50.0] - 2026-09-10

### Changed

- Merging an account records the merge as a new `governance_decisions` row naming the source and target ids, instead of running `UPDATE governance_decisions SET user_id = target WHERE user_id = source`. The table is append-only as of security migration 018, so that statement would now fail; re-attributing a decision would also misstate what was authorised for whom at the time. A reader following the target's trail finds the merge row and the source id in it. The row is no longer counted in `MergeResult.audit_rows`.

## [0.48.0] - 2026-09-08

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.46.0] - 2026-09-04

### Added

- `bulk_update_status` and `bulk_delete` apply one statement over `ANY($2)` for an id set, instead of one round trip per row. `bulk_delete` is a soft delete — it sets `UserStatus::Deleted` and leaves the account resolvable for audit.

### Fixed

- Anonymous visitors are out of the default user listings. `create_anonymous` stores every visitor as an ordinary `users` row, so `list`, `list_all`, `search` and `count` were presenting traffic as people — a page of 50 spent its budget on visitors before it reached an account. The exclusion is the default and the opt-in is explicit (`list_including_anonymous` and siblings, surfaced as `--include-anonymous`); `--role anonymous` is unaffected, since it routes through `find_by_role`.

## [0.44.0] - 2026-09-02

### Added

- User-keyed rate limits are counted in `user_rate_limit_buckets`, so a quota holds across replicas instead of each node granting the full allowance. The hourly `user_rate_limit_prune` job drops spent windows.

### Fixed

- User and session lookups behind an authorization decision read the primary.

## [0.38.0] - 2026-08-25

### Added

- `MERGE_EXCLUDED_SECURITY_TABLES` names the credential and auth-state tables `merge_users` deliberately leaves behind, and a test asserts each carries an `ON DELETE CASCADE` foreign key to `users`.

### Changed

- **Breaking:** the `users.name` `UNIQUE` constraint is dropped (migration `010`). Display names are not identities and collide legitimately; `find_by_name` orders by `created_at ASC` and takes the first row so the lookup stays deterministic.

## [0.27.0] - 2026-07-29

### Breaking

- **Breaking:** `users.email` is stored normalised (trimmed, lowercased) with a schema `CHECK`; migration `009_normalise_user_emails` rewrites existing rows and fails loudly on rows differing only by case, naming `admin users merge` as the remedy. `normalise_email` is exported and applied at every create and lookup.
- **Breaking:** `merge_users` runs as one transaction rekeying every user-data table (sessions, tasks, messages, contexts, MCP executions/artifacts/sessions, governance decisions, logs, AI requests, engagement/analytics events, outbox, files, link clicks, fingerprint associations) instead of two tables non-atomically. Security artifacts deliberately die with the source row via FK cascade. `MergeResult` gains `total_rows`.
- **Breaking:** `find_or_create_federated` links a federated sign-in whose IdP asserts a verified email to the existing account with that normalised email, instead of minting a duplicate user; unverified emails keep the synthetic `.federated.local` separation.
- **Breaking:** `cleanup_anonymous_users` honours `enforce` — when `false` it reports the would-delete count — and reads its window from the `retention_days` parameter (default 30).

### Changed

- `merge_users` deletes the source's quota buckets by the new `(subject_kind = 'user', subject_id)` key, matching the subject-keyed `ai_quota_buckets` schema.

### Added

- `UserService::promote_anonymous` moves an anonymous visitor's history onto their registered account, refusing non-anonymous sources and self-merges. `UserRepository::count_old_anonymous` backs observe-mode reporting.

## [0.26.0] - 2026-07-28

### Added

- `UserRepository::create_if_absent` and `UserService::create_if_absent` insert a user and return `None` when the name or email is already taken, rather than surfacing a unique violation. The auto-provisioning paths resolve the *same* well-known identity from several processes at once, so each one read "absent" and then raced to insert; every loser got back a driver error it could only classify by matching on the message text.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** the session analytics views are consolidated. `v_clean_traffic` and `v_engaged_traffic` are the canonical human-traffic predicate, `v_bot_sessions` carries the user-agent bot taxonomy, and the redundant `v_clean_human_traffic` plus the unused bot, referrer, and session analytics views are dropped (migration `008_canonical_traffic_views`). Migrate any external query that selected from a dropped view to the canonical three.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.

### Removed

- The `UserProviderImpl` wrapper is removed; `UserService` implements the user-provider trait directly.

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

### Breaking

- `AuthenticatedUser`: `department`, `with_department`, and `department()` removed and replaced by `attributes: BTreeMap<String, serde_json::Value>` with `with_attributes` and `attributes()`.

## [0.11.0] - 2026-05-20

### Changed
- Workspace-aligned release. Users repository surface unchanged.

## [0.10.0] - 2026-05-15

### Changed
- Migration SQL moved into `schema/migrations/NNN_*.sql` files, discovered by the
  crate `build.rs` and surfaced through `Extension::migrations()`.

## [0.9.2] - 2026-05-14

### Added
- API key issuance, hashing, and verification via `ApiKeyService`.
- Device certificate enrollment and rotation via `DeviceCertService`.
- `CleanupAnonymousUsersJob` re-export for scheduler registration.

### Changed
- Re-exported `UserProvider` and `RoleProvider` traits from `systemprompt-traits`.
- Migrated public errors to `thiserror`-derived `UserError` with `Result<T>` alias.

## [0.3.0] - 2026-04-22

### Changed
- Formatting cleanup in the `device_cert` repository.

## [0.1.21] - 2026-04-02

### Added
- `UserRepository::session_exists()` to check whether a session is active.
- `UserService::session_exists()` service method.
- Re-exported `CleanupAnonymousUsersJob` from the `jobs` module.

### Changed
- Exposed the `jobs` module for external registration.

## [0.1.18] - 2026-03-27

### Changed
- Upgraded to the Rust 2024 edition.

## [0.1.2] - 2026-02-03

### Changed
- Regenerated the SQLx offline query cache.

## [0.1.0] - 2026-02-02

### Changed
- First stable release; aligned to the workspace 0.1.0 version line.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.3] - 2026-01-22

### Changed
- Marked the users extension as required via `is_required() -> true`.

### Fixed
- Fixed schema validation for `VIEW`-based schemas.
- Added migration system infrastructure.

## [0.0.2] - 2026-01-22

### Changed
- Adopted the distributed schema registration pattern; each domain crate now owns its SQL schemas via the `Extension` trait.
- Removed centralised module loaders from `systemprompt-loader`.

### Fixed
- Fixed `include_str!` paths that pointed outside the crate directory.
- Ensured the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
