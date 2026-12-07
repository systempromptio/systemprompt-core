//! The settings proposal an agent sends: what validation refuses, the
//! reserved rule id of a kind switch, and how a switch edits the person's
//! own rules.

use systemprompt_identifiers::NotificationRuleId;
use systemprompt_models::notifications::{NotificationKind, RuleAction, RuleDecl, RuleMatch};
use systemprompt_models::sessions::{
    KindSwitch, PartApplied, ProposalRefusal, ProposedApprovalDefault, SettingsApplied,
    SettingsProposal, TopicFollow, is_reserved_hold_rule, kind_mute_rule, kind_switch_changes,
    kind_switch_rule_id, with_kind_switches,
};

fn proposal() -> SettingsProposal {
    SettingsProposal {
        notification_kinds: vec![KindSwitch {
            kind: "document.shared".to_owned(),
            on: false,
        }],
        topics: Vec::new(),
        approval_default: Some(ProposedApprovalDefault::AskEveryTime),
        reason: "You asked to be asked first.".to_owned(),
    }
}

fn shared() -> NotificationKind {
    NotificationKind::new(NotificationKind::SHARED).expect("a known kind")
}

#[test]
fn a_proposal_with_kinds_and_ask_every_time_is_valid() {
    assert_eq!(proposal().validate(), Ok(()));
}

#[test]
fn an_empty_proposal_is_refused() {
    let empty = SettingsProposal {
        notification_kinds: Vec::new(),
        approval_default: None,
        ..proposal()
    };
    assert_eq!(empty.validate(), Err(ProposalRefusal::Empty));
}

#[test]
fn loosening_to_follow_rules_is_refused() {
    let loosening = SettingsProposal {
        approval_default: Some(ProposedApprovalDefault::FollowRules),
        ..proposal()
    };
    assert_eq!(loosening.validate(), Err(ProposalRefusal::Loosening));
}

#[test]
fn a_proposal_without_a_reason_is_refused() {
    let silent = SettingsProposal {
        reason: "   ".to_owned(),
        ..proposal()
    };
    assert_eq!(silent.validate(), Err(ProposalRefusal::MissingReason));
}

#[test]
fn topics_are_refused() {
    let topics = SettingsProposal {
        topics: vec![TopicFollow {
            topic: "releases".to_owned(),
            follow: true,
        }],
        ..proposal()
    };
    assert_eq!(topics.validate(), Err(ProposalRefusal::TopicsUnavailable));
}

#[test]
fn a_kind_named_twice_or_malformed_is_refused() {
    let twice = SettingsProposal {
        notification_kinds: vec![
            KindSwitch {
                kind: "document.shared".to_owned(),
                on: false,
            },
            KindSwitch {
                kind: "document.shared".to_owned(),
                on: true,
            },
        ],
        ..proposal()
    };
    assert_eq!(
        twice.validate(),
        Err(ProposalRefusal::DuplicateKind("document.shared".to_owned()))
    );
    let malformed = SettingsProposal {
        notification_kinds: vec![KindSwitch {
            kind: "Not A Kind".to_owned(),
            on: false,
        }],
        ..proposal()
    };
    assert!(matches!(
        malformed.validate(),
        Err(ProposalRefusal::InvalidKind { .. })
    ));
}

#[test]
fn a_proposal_cannot_name_its_subject() {
    let named = serde_json::json!({
        "notification_kinds": [{"kind": "document.shared", "on": false}],
        "reason": "because",
        "user_id": "someone-else",
    });
    assert!(serde_json::from_value::<SettingsProposal>(named).is_err());
}

#[test]
fn the_kind_switch_rule_id_is_the_documented_uuid() {
    assert_eq!(
        kind_switch_rule_id(&shared()).as_str(),
        "c4e1607f-a12f-5103-8b34-a62203830af2"
    );
    let rule = kind_mute_rule(&shared());
    assert!(rule.action.mute);
    assert_eq!(rule.r#match.kinds, vec!["document.shared".to_owned()]);
}

#[test]
fn switching_kinds_leaves_the_other_rules_alone() {
    let mine = RuleDecl {
        id: NotificationRuleId::generate(),
        name: "mine".to_owned(),
        priority: 5,
        r#match: RuleMatch::default(),
        action: RuleAction::default(),
    };
    let off = with_kind_switches(vec![mine.clone()], &[(shared(), false)]);
    assert_eq!(off, vec![mine.clone(), kind_mute_rule(&shared())]);
    let again = with_kind_switches(off.clone(), &[(shared(), false)]);
    assert_eq!(again, off);
    let on = with_kind_switches(off, &[(shared(), true)]);
    assert_eq!(on, vec![mine]);
}

#[test]
fn a_partial_application_is_not_complete() {
    let partial = SettingsApplied {
        notification_kinds: PartApplied::Unavailable,
        approval_default: PartApplied::Applied,
    };
    assert!(!partial.complete());
    assert!(
        SettingsApplied {
            notification_kinds: PartApplied::Applied,
            approval_default: PartApplied::NotProposed,
        }
        .complete()
    );
}

#[test]
fn a_switch_names_only_its_reserved_ids() {
    let (clear, write) = kind_switch_changes(&[(shared(), false)]);
    assert_eq!(clear, vec![kind_switch_rule_id(&shared())]);
    assert_eq!(write, vec![kind_mute_rule(&shared())]);
    let (clear, write) = kind_switch_changes(&[(shared(), true)]);
    assert_eq!(clear, vec![kind_switch_rule_id(&shared())]);
    assert!(write.is_empty());
}

#[test]
fn the_hold_rule_prefixes_are_reserved() {
    assert!(is_reserved_hold_rule("settings_proposal:always_held"));
    assert!(is_reserved_hold_rule("approval_default:ask_every_time"));
    assert!(is_reserved_hold_rule("settings_proposal"));
    assert!(!is_reserved_hold_rule("channel_post"));
}
