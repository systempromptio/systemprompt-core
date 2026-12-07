//! Unit tests for the systemprompt-mobile crate.
//!
//! Tests cover:
//! - `InstanceAddress` parsing: which addresses name an instance
//! - `MobileError` as the mapping of every client failure
//! - `Instances::discover` against a stub instance
//! - `App`: the version check, the lifecycle and the admitted features
//! - `SignIn` and `Session` against the scripted instance
//! - the APNs device token text and the pairing-scan reading
//! - the managed configuration: default instance, lock and pinned key
//! - the sign-in snapshot folded to the shared sign-in view
//! - `App::model_choices` over the scripted instance's model catalog
//! - the person's document edits: their routes, bodies and refusals
//! - the paired-desktop model over the DynWork goldens, and the remote control
//!   over a fake desktop link and over the relay link to a scripted desktop

#[cfg(test)]
mod address;
#[cfg(test)]
mod app;
#[cfg(test)]
mod coalesce;
#[cfg(test)]
mod discovery;
#[cfg(test)]
mod error;
#[cfg(test)]
mod managed;
#[cfg(test)]
mod model_choices;
#[cfg(all(test, feature = "all-slices"))]
mod person_edit;
#[cfg(test)]
mod platform;
#[cfg(test)]
mod readme;
#[cfg(test)]
mod remote_control;
#[cfg(test)]
mod remote_model;
#[cfg(test)]
mod remote_relay;
#[cfg(test)]
mod sign_in;
#[cfg(test)]
mod sign_in_view;
#[cfg(all(test, feature = "all-slices"))]
mod week_runs;
