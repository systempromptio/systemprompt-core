//! The reference headless role registers core's device members except
//! routines, whose instance routes and farm the reference build cannot supply,
//! and seeds nothing a registered member requires.

use systemprompt::remote::reference_role;

#[test]
fn the_reference_role_registers_every_core_member_but_routines() {
    let role = reference_role();
    let ids: Vec<&str> = role
        .registrations
        .iter()
        .map(|registration| registration.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "governance",
            "drive",
            "brain",
            "notifications",
            "slack",
            "work",
            "remote",
        ]
    );
    assert!(!ids.contains(&"routines"));
    assert_eq!(role.host.as_str(), "harness");
}
