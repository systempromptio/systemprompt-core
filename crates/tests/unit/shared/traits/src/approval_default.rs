//! A person's approval default on the wire: two snake-case values, follow the
//! rules by default, nothing else read.

use systemprompt_traits::ApprovalDefault;

#[test]
fn the_default_follows_the_rules() {
    assert_eq!(ApprovalDefault::default(), ApprovalDefault::FollowRules);
    assert!(!ApprovalDefault::FollowRules.asks_every_time());
    assert!(ApprovalDefault::AskEveryTime.asks_every_time());
}

#[test]
fn each_value_round_trips_as_its_stored_text() {
    for value in [ApprovalDefault::FollowRules, ApprovalDefault::AskEveryTime] {
        assert_eq!(ApprovalDefault::parse(value.as_str()), Some(value));
        assert_eq!(value.to_string(), value.as_str());
        let wire = serde_json::to_value(value).expect("serialise");
        assert_eq!(wire, serde_json::Value::String(value.as_str().to_owned()));
        let read: ApprovalDefault = serde_json::from_value(wire).expect("deserialise");
        assert_eq!(read, value);
    }
}

#[test]
fn no_other_value_is_read() {
    for text in [
        "never_ask",
        "ask",
        "allow",
        "AskEveryTime",
        "FOLLOW_RULES",
        "",
    ] {
        assert_eq!(ApprovalDefault::parse(text), None, "{text}");
        let read =
            serde_json::from_value::<ApprovalDefault>(serde_json::Value::String(text.to_owned()));
        assert!(read.is_err(), "{text}");
    }
}
