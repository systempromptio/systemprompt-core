//! Unit tests for the systemprompt-relay crate, through its public API.
//!
//! - ids, envelope, credential: the wire shapes and the secrets
//! - ring, rate, limits: the typed limits
//! - hub, hint: routing, presence, holding, revocation and the change hint
//! - audit, schema: the events and the declarative tables
//! - tunnel: a phone and a desktop paired through the hub end to end
//! - pg_store, pg_mobile, pg_watch: `PgRelayStore`, the hint listener and the
//!   sweeper against Postgres (`DATABASE_URL`; each test returns early with a
//!   named reason when it is unset)

#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod credential_tests;
#[cfg(test)]
mod envelope_tests;
#[cfg(test)]
mod hint_tests;
#[cfg(test)]
mod hub_tests;
#[cfg(test)]
mod ids_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod pg_mobile_tests;
#[cfg(test)]
mod pg_store_tests;
#[cfg(test)]
mod pg_support;
#[cfg(test)]
mod pg_watch_tests;
#[cfg(test)]
mod rate_tests;
#[cfg(test)]
mod ring_tests;
#[cfg(test)]
mod schema_tests;
#[cfg(test)]
mod support;
#[cfg(test)]
mod tunnel_tests;
