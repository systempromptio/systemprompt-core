# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.84.0] - 2026-11-20

### Breaking

- `OutboxChannel` gains `AgUiMany`. Migrate an exhaustive match by adding the arm.

### Added

- `EventRouter::route_agui_many`: one AG-UI event for many users as a single outbox row (channel `agui_many`), fanned out locally by `PostgresEventBridge`.

## [0.78.0] - 2026-11-04

### Added

- `event_outbox_backlog` (migration `010_outbox_backlog`): pending-row deltas per consumer, appended by statement triggers on `event_outbox`, so a backlog read sums deltas instead of counting the ledger. `refresh_event_outbox_backlog` recounts queued consumers and `compact_event_outbox_backlog` reduces the rows to one per consumer; the migration queues every consumer with rows for one recount.
- `OutboxConsumer::pending`, a consumer's pending count and the age of its oldest row in seconds.
- `DeliveryBatch::entries`, `acknowledge` and `commit`: a consumer walks the claimed rows, acknowledges each one it finished and commits the round once. A row left unacknowledged is released unprocessed at commit.

## [0.77.0] - 2026-11-01

### Added

- `OutboxConsumer::replay_window` reads a consumer's facts in a time window, processed or not, ordered by `(created_at, id)` and keyset-paged, without locking; `OutboxReplayWindow`, `ReplayItem` and `ReportingFactRaw` carry the window and the rows.

### Changed

- Outbox rows are stamped with a per-process origin (`<instance>#<pid>`); leases and owner rows keep the instance id.

### Fixed

- The outbox row and its `NOTIFY` commit in one transaction, and the outbox insert takes one row.

## [0.76.0] - 2026-10-29

### Breaking

- **Breaking:** `SseEvent` gains `FactOnly` and `Topic`, and `OutboxChannel` gains `Fact`. Migrate by adding arms (or a wildcard) to exhaustive matches.

### Added

- `TopicBroadcaster::subscribe_resumable` and `publish_relay_lost`; a relay-lost event reaches only resumable subscriptions.
- `NOTIFICATION_FACTS_CHANNEL`, the channel the notifications consumer wakes on.

### Fixed

- The cross-replica relay notices a dropped listener session and replays the outbox rows it missed, or sends `topic.relay_lost` to every topic; an outbox row it cannot read is announced as relay-lost.
- The relay replays a window wide enough for a long outbox transaction that commits during an outage, and remembers delivered ids by time.
- The relay reconnect backoff is jittered.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `EventBroadcasters` gains `topics` and `OutboxChannel` gains `Topic`. Migrate by adding arms (or a wildcard) to exhaustive matches and the field to struct literals.

### Added

- The document-scoped live channel and typed awareness events.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `CONTEXT_BROADCASTER`, `AGUI_BROADCASTER`, `A2A_BROADCASTER` and `ANALYTICS_BROADCASTER` are removed in favour of `EventBroadcasters`; `EventRouter::local_only`, `EventRouter::with_outbox` and `PostgresEventBridge::new` take the `Arc<EventBroadcasters>`, and the `route_*_local` functions are methods. Migrate by reading `AppContext::event_broadcasters()`.
- **Breaking:** `PostgresEventBridge::into_idle_handle` builds an idle `EventBridgeHandle` that `start()` starts once. Migrate by calling `ctx.event_bridge().start()`.
- `LoggingRepository::cleanup_old_logs(older_than)` is `purge_before(cutoff, batch)` and `DurableOutbox::prune_processed_before(cutoff)` is `purge_processed_before(cutoff, batch)` with `count_processed_before`; both delete in bounded batches. Migrate by passing a batch size and looping until a call returns 0.

### Changed

- The cache listener accepts `config:<plane>` payloads and advances the matching config `CacheDomain`.

## [0.70.0] - 2026-10-18

### Changed

- **Breaking:** `PostgresEventBridge::new` takes a `CacheEpochs`; writes to gateway policies, access-control rules and token revocations notify every replica, which drops its cached copy.

## [0.63.0] - 2026-10-07

### Breaking

- **Breaking:** `EventRouter` is a value (`EventRouter::local_only()`, `EventRouter::with_outbox(pool, instance_id)`) carried by `AppContext::event_router()`; `EventRouter::install_relay` and the process-global outbox are removed and `route_{agui,a2a,system,analytics}` are methods. `PostgresEventBridge::router` returns a router over its own outbox. Dropping an `EventBridgeHandle` aborts its task.

### Added

- `EventBridgeHandle::listening` resolves once the relay's `LISTEN` is in place, so a `NOTIFY` committed afterwards is guaranteed to arrive.
- An `OwnerReassignment` for `event_outbox`, so an account merge moves this crate's rows itself.

### Changed

- The durable outbox queries live in the outbox repository.

## [0.60.0] - 2026-09-23

### Removed

- Migration `009_retire_reporting_capture` deletes every `event_outbox` row of the retired `analytics_reporting` consumer and drops `sp_capture_reporting_change` (CASCADE, taking any `reporting_capture*` trigger still bound to a source table), `sp_reporting_fact`, `sp_reporting_project`, the `event_outbox_reporting_revision` sequence and the outbox privacy routines. `reporting_capture.sql` and `reporting_privacy.sql` are no longer part of the declarative schema.

### Breaking

- **Breaking:** `OutboxChannel::Reporting` is removed. Nothing produces or consumes the `reporting` channel since the projection was retired, and migration `009_retire_reporting_capture` deletes its queued rows.

## [0.59.1] - 2026-09-23

### Fixed

- Migration 008 restores `event_outbox_actor_id_nonempty`. Migration 007 dropped
  the auto-named `event_outbox_actor_id_check` on the premise that 001's named
  constraint stood beside it; restoring a release snapshot stamps that 001-era
  `ALTER` rather than executing it, so the auto-named check was the only one and
  007 left `event_outbox.actor_id` unguarded on every upgrading instance.

## [0.59.0] - 2026-09-22

### Changed

- `sp_capture_reporting_change` keeps its name and contract but runs once per statement over transition tables, so a bulk insert, a settlement update or a retention delete costs one `INSERT … SELECT` into the outbox instead of one trigger firing per row; the unchanged-projected-columns rule and the tombstone-plus-row pair for a key change are preserved as set operations. It no longer calls `pg_notify` — the worker polls, and the SSE bridge only ever loaded a reporting row to discard it. A row-level branch remains because the installer replaces function bodies before it runs migrations, so a database mid-upgrade still fires the old trigger shape into this body.
- The outbox worker claims and applies in batches of 1 000 under one transaction instead of one transaction per fact. A batch that fails is re-driven in halves until the offending fact stands alone; that fact stays pending, is skipped for the rest of the drain and is named in the error, so one poison fact no longer blocks the queue.
- `prepare_reporting_privacy` fences claims and delivers the pending facts itself rather than raising, and raises `55000` only for a claim still in flight or a backlog above 100 000. The compaction jobs stop failing under load.

### Fixed

- `event_outbox.actor_id` no longer carries the same CHECK twice on an established database (migration `007_drop_duplicate_actor_id_check`).

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `GenericBroadcaster::connected_users` returns `Vec<UserId>` and, with `connection_info`, is synchronous; the registry is keyed by `UserId`/`ConnectionId`.
- **Breaking:** `EventRouter::route_*` return `RouteOutcome { local, relay }` where `relay` is `RelayOutcome::{NotInstalled, Relayed, Failed(RelayError)}`; `into_local_logged()` yields the previous counts and warns on a failed relay. Migrate by reading `.local` or calling `into_local_logged()`.
- **Breaking:** `PostgresEventBridge::start` returns an `EventBridgeHandle` (`status()` → `RelayStatus::{NotStarted, Listening, Reconnecting, Stopped}`, `shutdown()` cancels and joins the task); the process-global `is_listening()` is removed. Migrate by keeping the handle and asking it.

### Added

- `services::durable::DurableOutbox`: opt-in transactional facts and durable consumer acknowledgement in the existing SSE outbox — `append` takes the source transaction, actor, typed SSE event and a `ReportingFact<T>`; a consumer `claim`s with a row lock (`SKIP LOCKED`), writes its projection on `Delivery::connection` and `acknowledge`s in the same transaction; dropping a delivery leaves it pending. Pending facts survive relay cleanup; the `reporting` channel (`OutboxChannel::Reporting`) is skipped by the SSE bridge. Migration 004 adds `consumer`, `fact` and `processed_at` to `event_outbox`; apply it and upgrade every relay before enabling durable producers.
- `services::durable::OutboxConsumer`: the claim-only side of the outbox (`new(pool)`, `claim`); `DurableOutbox` keeps `append` and `prune_processed_before`. Migrate a consumer that only claimed through `DurableOutbox::claim` to `OutboxConsumer::new(pool).claim(..)`.
- `reporting_capture.sql` / `reporting_privacy.sql` (migrations 005–006): `sp_capture_reporting_change` and the outbox privacy functions (`begin_reporting_outbox_privacy`, `reporting_privacy_changes`) that make a user-privacy mutation wait for pending committed evidence.

### Fixed

- `/health` no longer reports a listening relay before the bridge has started.
- `ConnectionGuard` unregisters synchronously on drop; it no longer spawns onto a runtime that may be gone at shutdown.
- A slow SSE consumer whose channel is full has its stream closed (so the client reconnects) instead of being silently dropped from fan-out while still receiving heartbeats.

## [0.48.0] - 2026-09-08

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.44.0] - 2026-09-02

### Fixed

- The cross-replica relay no longer redelivers a node's own events to it. `event_outbox` rows carry `origin_instance_id` and the bridge skips its own, so subscribers on the emitting node were receiving every event twice on any deployment with more than one replica.

## [0.29.0] - 2026-08-04

### Added

- `systemprompt_events::is_listening` reports whether the cross-replica relay currently holds a listener. It reads `true` in a deployment that never starts a bridge, so the absence of a relay is not mistaken for a broken one, and flips to `false` only once a bridge has failed to establish `LISTEN` and has not recovered.
- A listener that fails with SQLSTATE `25006` (`read_only_sql_transaction`) is named for what it is: the pool points at a read-only standby, and `LISTEN`/`NOTIFY` requires the primary. The error says which knob fixes it (`database_write_url`) rather than surfacing the raw driver message, which reads as a transient connection fault.

### Changed

- Listener reconnection backs off exponentially from 1s to a 60s cap and resets on success, instead of retrying every 5s forever. A relay pointed at a standby never recovers on its own, and the fixed interval turned a misconfiguration into a permanent once-per-5s error stream against the database.
- Opening the listener is one fallible step rather than two: `PgListener::connect_with` and `LISTEN` shared a retry path but reported through separate branches that could drift.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.

### Changed

- The outbox-row identifier is typed through the repository lookup surface.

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

### Added
- Postgres event outbox. A new outbox repository persists domain events under a transactional contract; a `LISTEN`/`NOTIFY` bridge on the `systemprompt_events` channel relays them to subscribers on every replica.
- `OUTBOX_CHANNEL` constant naming the relay channel for in-process subscribers.

## [0.9.2] - 2026-05-14

### Added
- `EventError` and `EventResult` as the crate's public, `thiserror`-derived error surface.
- `AnalyticsBroadcaster`, `ANALYTICS_BROADCASTER`, and `EventRouter::route_analytics` for analytics-event fan-out.
- `ConnectionGuard` RAII wrapper that unregisters SSE connections on drop.
- `standard_keep_alive`, `HEARTBEAT_INTERVAL`, and `HEARTBEAT_JSON` for SSE keep-alive configuration.
- `ToSse` impl for `CliOutputEvent` to support CLI streaming.

### Changed
- Routed `EventRouter::route_agui` and `route_a2a` to mirror events onto `CONTEXT_BROADCASTER` for the unified context stream.

## [0.1.18] - 2026-03-27

### Changed
- Upgraded to Rust 2024 edition.

## [0.1.3] - 2026-02-03

### Removed
- **Breaking:** `WebhookUserEventPublisher` — migrate by switching to the cloud activity API in `systemprompt-cloud`.
- Unused dependencies `hmac`, `sha2`, `hex`, `chrono`, `reqwest`, and `systemprompt-traits`.

## [0.1.0] - 2026-02-02

### Changed
- Aligned to the workspace 0.1.0 stable release.

## [0.0.13] - 2026-01-27

### Changed
- Version bump for workspace consistency.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure.

### Fixed
- Schema validation for view-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- **Breaking:** Centralized module loaders removed from `systemprompt-loader` in favor of distributed schema registration — migrate by registering schemas through the `Extension` trait on the owning domain crate.
- Each domain crate now owns its SQL schemas via the `Extension` trait.

### Fixed
- `include_str!` paths that pointed outside the crate directory.
- Standalone compilation when the crate is fetched from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
