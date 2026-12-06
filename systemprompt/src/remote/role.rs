//! The reference binary's headless role: host id `harness`, the systemprompt
//! brand, the `.systemprompt` project layout and core's device members.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::config::Layout;
use systemprompt_harness::contract::Dependencies;
use systemprompt_harness::extension::HostInfo;
use systemprompt_harness::members::core_members;
use systemprompt_identifiers::HostId;

use super::HeadlessRole;

#[must_use]
pub fn reference_role() -> HeadlessRole {
    HeadlessRole {
        host: HostId::new("harness"),
        info: HostInfo {
            product: "systemprompt",
            display_name: "systemprompt remote role",
            version: env!("CARGO_PKG_VERSION"),
        },
        layout: Layout::new(".systemprompt", "harness.json"),
        registrations: core_members(),
        seeds: Dependencies::new(),
    }
}
