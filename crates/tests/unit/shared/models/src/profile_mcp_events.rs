use std::time::Duration;

use systemprompt_manifest::profile::McpEventsProfile;

#[test]
fn mcp_events_defaults_bound_a_stream() {
    let profile = McpEventsProfile::default();
    assert_eq!(profile.heartbeat(), Duration::from_secs(30));
    assert_eq!(profile.max_stream_lifetime(), Duration::from_secs(3600));
    assert_eq!(profile.max_streams_per_user, 32);
    assert_eq!(profile.max_streams_per_service_account, 256);
}

#[test]
fn a_partial_mcp_events_block_keeps_the_other_defaults_and_clamps_the_heartbeat() {
    let profile: McpEventsProfile =
        serde_yaml::from_str("heartbeat_secs: 600\nmax_streams_per_user: 4\n").expect("parses");
    assert_eq!(profile.heartbeat(), Duration::from_secs(60));
    assert_eq!(profile.max_streams_per_user, 4);
    assert_eq!(profile.max_streams_per_service_account, 256);
    assert_eq!(profile.max_stream_lifetime(), Duration::from_secs(3600));
    let low: McpEventsProfile = serde_yaml::from_str("heartbeat_secs: 1\n").expect("parses");
    assert_eq!(low.heartbeat(), Duration::from_secs(5));
}

#[test]
fn an_unknown_mcp_events_field_is_refused() {
    assert!(serde_yaml::from_str::<McpEventsProfile>("retention_hours: 1\n").is_err());
}
