//! Every owner id the composition's reservation table names is a valid
//! extension id listed once in `CORE_MEMBER_IDS`, so the kernel's owner
//! re-check never meets an owner an install could take, and no core member id
//! is spelled twice.

use std::collections::HashSet;

use systemprompt::composition::{CORE_MEMBER_IDS, reservations};
use systemprompt_extension::reserved::KERNEL_OWNER;

use crate::probe::reservation_owners;

#[test]
fn every_reservation_owner_is_a_core_member_id() {
    for owner in reservation_owners() {
        assert!(
            CORE_MEMBER_IDS.contains(&owner),
            "{owner} holds reservation rows but is missing from CORE_MEMBER_IDS"
        );
        assert!(reservations().is_core_id(owner), "{owner} is not a core id");
    }
}

#[test]
fn every_reservation_owner_is_a_valid_extension_id() {
    for owner in reservation_owners() {
        assert!(
            systemprompt_identifiers::ExtensionId::try_new(owner).is_ok(),
            "{owner} names an invalid extension id"
        );
    }
}

#[test]
fn core_member_ids_are_pairwise_distinct() {
    let ids: HashSet<&str> = CORE_MEMBER_IDS.iter().copied().collect();
    assert_eq!(
        ids.len(),
        CORE_MEMBER_IDS.len(),
        "a core member id is listed twice"
    );
}

#[test]
fn the_relay_route_member_is_listed_once_through_its_reservation_rows() {
    assert!(reservation_owners().contains("relay-http"));
    assert_eq!(
        CORE_MEMBER_IDS
            .iter()
            .filter(|id| **id == "relay-http")
            .count(),
        1
    );
}

#[test]
fn the_kernel_owner_is_a_core_member_id_and_an_install_id_is_not() {
    assert!(CORE_MEMBER_IDS.contains(&KERNEL_OWNER));
    assert!(reservations().is_core_id(KERNEL_OWNER));
    assert!(!reservations().is_core_id("probe-install"));
}

#[test]
fn every_member_id_the_api_spells_is_a_core_id() {
    for id in [
        "gateway-http",
        "files-http",
        "marketplace-http",
        "identity-http",
        "agent-http",
        "mcp-http",
        "cloud",
    ] {
        assert!(
            reservations().is_core_id(id),
            "{id} drifted from the core member ids"
        );
    }
}
