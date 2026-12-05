//! Integration tests for the gateway audit / `ContextId` derivation surface.
//!
//! The `context_id_*` and `payload_*` modules are pure and do not require a
//! database. The `audit_concurrency` module exercises `GatewayAudit::new`
//! against a live Postgres and requires `DATABASE_URL` pointing at a fully
//! migrated test database (run `systemprompt-test-migrate` first).

#[cfg(test)]
mod audit_concurrency;
#[cfg(test)]
mod audit_fail;
#[cfg(test)]
mod audit_session_concurrency;
#[cfg(test)]
mod ba6f9208_replay;
#[cfg(test)]
mod context_id_derivation;
#[cfg(test)]
mod in_process_client;
#[cfg(test)]
mod journal_group_commit;
#[cfg(test)]
mod journal_recovery;
#[cfg(test)]
mod journal_throughput;
#[cfg(test)]
mod payload_truncation;
#[cfg(test)]
mod quota_accounting;
#[cfg(test)]
mod quota_denial;
#[cfg(test)]
mod quota_exit_paths;
#[cfg(test)]
mod quota_reserve;
#[cfg(test)]
mod stream_tap_cap;
#[cfg(test)]
mod stream_tap_dropped;
#[cfg(test)]
mod stream_tap_frame_cap;
#[cfg(test)]
mod stream_tap_pipeline;
#[cfg(test)]
mod stream_tap_raw;
#[cfg(test)]
mod stream_tap_unmetered;
#[cfg(test)]
mod support;
#[cfg(test)]
mod user_key_billing;
