//! Unit tests for the systemprompt-relay-entry crate, over an in-memory store
//! with the Postgres store's rules.
//!
//! - desktop: which tokens are a desktop
//! - pairing: create, claim, list and revoke over the routes
//! - mobile: PKCE, the parameters, the page and the whole sign-in
//! - sweeper: revocations made behind the routes cut the hub
//! - socket: the tunnel loop over a real server and WebSocket clients
//! - phase proof: a phone drives a desktop's engine session through the relay

#[cfg(test)]
mod desktop_tests;
#[cfg(test)]
mod memory_mobile;
#[cfg(test)]
mod memory_store;
#[cfg(test)]
mod mobile_flow_tests;
#[cfg(test)]
mod mobile_params_tests;
#[cfg(test)]
mod pairing_tests;
#[cfg(test)]
mod phase_proof_tests;
#[cfg(test)]
mod phase_support;
#[cfg(test)]
mod route_gate_tests;
#[cfg(test)]
mod socket_support;
#[cfg(test)]
mod socket_tests;
#[cfg(test)]
mod support;
#[cfg(test)]
mod sweeper_tests;
