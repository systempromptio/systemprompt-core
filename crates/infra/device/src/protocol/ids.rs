//! The device's typed identifiers.
//!
//! They are the `systemprompt-identifiers` ones: an account entry, the instance
//! key that namespaces managed content as `<key>-<id>`, and the installation id
//! that feeds the device fingerprint.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_identifiers::{AccountId, InstallId, InstanceKey};
