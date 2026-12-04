//! The reference binary's headless role: host id `harness`, the systemprompt
//! brand, the `.systemprompt` project layout and core's device members
//! except routines.
//!
//! Routines is left out on purpose: its client syncs through instance routes
//! and a farm that a product host supplies as a `RoutinesConfig`, and core's
//! instance serves none of them, so the reference build has no legitimate
//! value to seed it with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::config::Layout;
use systemprompt_harness::contract::Dependencies;
use systemprompt_harness::extension::HostInfo;
use systemprompt_harness::members::core_members;
use systemprompt_harness::members::routines::RoutinesExtension;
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
        registrations: core_members()
            .into_iter()
            .filter(|registration| registration.id != RoutinesExtension::ID)
            .collect(),
        seeds: Dependencies::new(),
    }
}
