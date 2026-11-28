//! Unit tests for the systemprompt-mobile crate.
//!
//! Tests cover:
//! - `InstanceAddress` parsing: which addresses name an instance
//! - `MobileError` as the mapping of every client failure
//! - `Instances::discover` against a stub instance
//! - `App`: the version check, the lifecycle and the admitted features

#[cfg(test)]
mod address;
#[cfg(test)]
mod app;
#[cfg(test)]
mod discovery;
#[cfg(test)]
mod error;
