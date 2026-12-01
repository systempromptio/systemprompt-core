//! The eight behaviours of the harness's live test package, re-expressed
//! against the scripted instance: no real instance, no model, loopback only.
//!
//! Each test starts its own scripted instance, signs a fresh data root in
//! through the headless `login` (which pins the manifest key), and exercises
//! the same harness and device code the live tests did: discovery and the PAT
//! exchange, the heartbeat, the signed manifest and its application, the model
//! list, the hook routes, the Brain probe, the notifications feed, and one
//! governed step through the headless `run`. The harness release feed is
//! driven by the update slice the harness links: check, download, verify.

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod feeds_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod hooks_tests;
#[cfg(test)]
mod manifest_tests;
#[cfg(test)]
mod mobile_chat_tests;
#[cfg(test)]
mod mobile_contract_tests;
#[cfg(test)]
mod mobile_faults_tests;
#[cfg(test)]
mod mobile_fixture;
#[cfg(test)]
mod mobile_gaps_tests;
#[cfg(test)]
mod mobile_notify_tests;
#[cfg(test)]
mod mobile_tests;
#[cfg(test)]
mod phone_access_tests;
#[cfg(test)]
mod release_tests;
#[cfg(test)]
mod serve_tests;
#[cfg(test)]
mod session_tests;
