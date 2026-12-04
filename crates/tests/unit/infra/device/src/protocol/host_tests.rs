use systemprompt_device::protocol::targets::{enables_host, entry_targets_host, rule_targets_host};
use systemprompt_identifiers::HostId;

fn harness() -> HostId {
    HostId::new("harness")
}

#[test]
fn enabled_hosts_must_name_the_host() {
    assert!(enables_host(
        &[HostId::new("claude-code"), harness()],
        &harness()
    ));
    assert!(!enables_host(&[HostId::new("claude-code")], &harness()));
    assert!(!enables_host(&[], &harness()));
}

#[test]
fn entries_without_hosts_target_every_host() {
    assert!(entry_targets_host::<&str>(&[], &harness()));
    assert!(entry_targets_host(&["codex", "harness"], &harness()));
    assert!(!entry_targets_host(&["codex"], &harness()));
}

#[test]
fn rules_need_an_explicit_host() {
    assert!(!rule_targets_host::<&str>(&[], &harness()));
    assert!(rule_targets_host(&["harness"], &harness()));
    assert!(!rule_targets_host(&["claude-code"], &harness()));
}

#[test]
fn the_rules_answer_for_any_host_id() {
    let other = HostId::new("acme-agent");
    assert!(enables_host(std::slice::from_ref(&other), &other));
    assert!(!enables_host(std::slice::from_ref(&other), &harness()));
    assert!(rule_targets_host(&["acme-agent"], &other));
    assert!(!rule_targets_host(&["harness"], &other));
}
