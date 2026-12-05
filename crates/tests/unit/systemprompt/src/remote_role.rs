//! The reference headless role registers core's device members, the
//! governance extension alone, and seeds nothing a registered member requires.

use systemprompt::remote::reference_role;

#[test]
fn the_reference_role_registers_the_governance_member_only() {
    let role = reference_role();
    let ids: Vec<&str> = role
        .registrations
        .iter()
        .map(|registration| registration.id.as_str())
        .collect();
    assert_eq!(ids, ["governance"]);
    assert_eq!(role.host.as_str(), "harness");
}
