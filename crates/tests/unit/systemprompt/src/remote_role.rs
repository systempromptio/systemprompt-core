//! The reference headless role registers core's device members, the
//! governance and session-tools extensions, and seeds nothing itself: the
//! session store the session tools require is seeded by the composition root.

use systemprompt::remote::reference_role;

#[test]
fn the_reference_role_registers_the_governance_and_session_tools_members() {
    let role = reference_role();
    let ids: Vec<&str> = role
        .registrations
        .iter()
        .map(|registration| registration.id.as_str())
        .collect();
    assert_eq!(ids, ["governance", "session-tools"]);
    assert_eq!(role.host.as_str(), "harness");
}
