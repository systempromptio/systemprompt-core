//! The host id core's harness composition presents to an instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::HostId;

pub const HARNESS_HOST: &str = "harness";

#[must_use]
pub fn harness_host() -> HostId {
    HostId::new(HARNESS_HOST)
}
