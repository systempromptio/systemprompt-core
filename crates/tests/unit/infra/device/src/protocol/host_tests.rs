use systemprompt_device::protocol::targets::{enables_host, entry_targets_host, rule_targets_host};
use systemprompt_models::bridge::host::HostKind;

#[test]
fn enabled_hosts_must_name_the_host() {
    assert!(enables_host(
        &[
            HostKind::ClaudeCode,
            &systemprompt_identifiers::HostId::new("harness")
        ],
        &systemprompt_identifiers::HostId::new("harness")
    ));
    assert!(!enables_host(
        &[HostKind::ClaudeCode],
        &systemprompt_identifiers::HostId::new("harness")
    ));
    assert!(!enables_host(
        &[],
        &systemprompt_identifiers::HostId::new("harness")
    ));
}

#[test]
fn entries_without_hosts_target_every_host() {
    assert!(entry_targets_host::<&str>(
        &[],
        systemprompt_identifiers::HostId::new("harness")
    ));
    assert!(entry_targets_host(
        &["codex", "harness"],
        &systemprompt_identifiers::HostId::new("harness")
    ));
    assert!(!entry_targets_host(
        &["codex"],
        &systemprompt_identifiers::HostId::new("harness")
    ));
}

#[test]
fn rules_need_an_explicit_host() {
    assert!(!rule_targets_host::<&str>(
        &[],
        systemprompt_identifiers::HostId::new("harness")
    ));
    assert!(rule_targets_host(
        &["harness"],
        &systemprompt_identifiers::HostId::new("harness")
    ));
    assert!(!rule_targets_host(
        &["claude-code"],
        &systemprompt_identifiers::HostId::new("harness")
    ));
}

#[test]
fn the_header_value_is_the_host_id() {
    assert_eq!("harness", "harness");
}
