//! `remote:`: absent caps take the defaults, named caps parse, and
//! validation refuses a zero cap, a per-user cap above the per-node one and a
//! cap above the bound.

use serde_yaml::Value;
use systemprompt_manifest::Profile;
use systemprompt_manifest::profile::RemoteProfile;

use crate::profile_services_sources::local_profile;

fn with_remote(block: &str) -> Result<Profile, serde_yaml::Error> {
    let Value::Mapping(mut map) = serde_yaml::to_value(local_profile()).expect("profile to yaml")
    else {
        panic!("profile serialises to a mapping");
    };
    map.insert(
        Value::String("remote".to_owned()),
        serde_yaml::from_str(block).expect("block yaml"),
    );
    serde_yaml::from_value(Value::Mapping(map))
}

fn refusal(block: &str) -> String {
    with_remote(block)
        .expect("parses")
        .validate()
        .expect_err("refused")
        .to_string()
}

#[test]
fn absent_caps_take_the_defaults() {
    let profile = with_remote("{enabled: true}").expect("parses");
    assert_eq!(profile.remote.per_user_sessions, 2);
    assert_eq!(profile.remote.per_node_sessions, 8);
    assert_eq!(
        profile.remote.per_user_sessions,
        RemoteProfile::DEFAULT_PER_USER_SESSIONS
    );
    assert_eq!(
        profile.remote.per_node_sessions,
        RemoteProfile::DEFAULT_PER_NODE_SESSIONS
    );
    assert_eq!(local_profile().remote, RemoteProfile::default());
    assert!(profile.remote.validation_errors().is_empty());
}

#[test]
fn named_caps_parse_and_validate() {
    let profile = with_remote("{enabled: true, per_user_sessions: 3, per_node_sessions: 12}")
        .expect("parses");
    assert_eq!(profile.remote.per_user_sessions, 3);
    assert_eq!(profile.remote.per_node_sessions, 12);
    assert!(profile.remote.validation_errors().is_empty());
}

#[test]
fn a_zero_cap_is_refused() {
    let err = refusal("{per_user_sessions: 0}");
    assert!(err.contains("remote.per_user_sessions"), "{err}");
    let err = refusal("{per_user_sessions: 0, per_node_sessions: 0}");
    assert!(err.contains("remote.per_node_sessions"), "{err}");
}

#[test]
fn a_per_user_cap_above_the_per_node_cap_is_refused() {
    let err = refusal("{per_user_sessions: 9, per_node_sessions: 8}");
    assert!(
        err.contains("must not exceed remote.per_node_sessions"),
        "{err}"
    );
}

#[test]
fn a_cap_above_the_bound_is_refused() {
    let over = RemoteProfile::MAX_SESSIONS + 1;
    let err = refusal(&format!("{{per_node_sessions: {over}}}"));
    assert!(err.contains("remote.per_node_sessions"), "{err}");
    assert!(
        err.contains(&RemoteProfile::MAX_SESSIONS.to_string()),
        "{err}"
    );
}

#[test]
fn an_unknown_key_is_refused() {
    let err = with_remote("{per_user_cap: 3}").expect_err("unknown key refused");
    assert!(err.to_string().contains("per_user_cap"), "{err}");
}
