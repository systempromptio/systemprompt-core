//! Tests for the members of the device composition that ship with core.

use systemprompt_harness::contract::SpExtensions;
use systemprompt_harness::governance::GovernanceExtension;
use systemprompt_harness::members::{SessionToolsExtension, core_members};

#[test]
fn core_registers_governance_and_the_session_tools() {
    let ids: Vec<_> = core_members()
        .into_iter()
        .map(|registration| registration.id)
        .collect();
    assert_eq!(
        ids,
        vec![GovernanceExtension::ID, SessionToolsExtension::ID]
    );
}

#[test]
fn the_registered_composition_builds_from_core_members() {
    assert!(SpExtensions::registered().is_ok());
}
