//! A member's bot reason is stored `<member>:<slug>` beside core's closed
//! reasons, and the stored value parses back to its origin.

use systemprompt_identifiers::ExtensionId;
use systemprompt_models::analytics::{
    BehavioralBotReason, BotReasonSlug, MemberBotReason, MemberBotReasonError, SessionBotReason,
};

fn member(id: &str) -> ExtensionId {
    ExtensionId::parse(id).expect("a well-formed member id")
}

#[test]
fn a_member_reason_is_stored_under_its_member_namespace() {
    let slug = BotReasonSlug::parse("template_ua").expect("slug");
    let reason = MemberBotReason::new(member("site-ops"), slug, 40).expect("reason");
    let stored = SessionBotReason::from(reason.clone());
    assert_eq!(stored.stored(), "site-ops:template_ua");
    assert_eq!(stored.score(), 40);
    assert_eq!(reason.to_string(), "site-ops:template_ua");
}

#[test]
fn core_reasons_keep_their_bare_strings() {
    for reason in BehavioralBotReason::ALL {
        let stored = SessionBotReason::from(reason);
        assert_eq!(stored.stored(), reason.as_str());
        assert_eq!(stored.score(), reason.score());
        assert!(!reason.as_str().contains(':'));
        assert_eq!(
            SessionBotReason::parse_stored(reason.as_str(), reason.score()),
            Some(SessionBotReason::Core(reason))
        );
    }
}

#[test]
fn a_stored_member_reason_parses_back_to_its_member() {
    let parsed = SessionBotReason::parse_stored("site-ops:residential_proxy", 25);
    let Some(SessionBotReason::Member(reason)) = parsed else {
        panic!("a namespaced value is a member reason: {parsed:?}");
    };
    assert_eq!(reason.member().as_str(), "site-ops");
    assert_eq!(reason.slug().as_str(), "residential_proxy");
    assert_eq!(reason.score(), 25);
}

#[test]
fn malformed_slugs_scores_and_namespaces_are_refused() {
    for slug in ["", "Upper", "1st", "has:colon", "dash-ed", &"a".repeat(65)] {
        assert_eq!(
            BotReasonSlug::parse(slug),
            Err(MemberBotReasonError::MalformedSlug(slug.to_owned()))
        );
    }
    let slug = BotReasonSlug::parse("ok").expect("slug");
    for score in [0, -5, 101] {
        assert_eq!(
            MemberBotReason::new(member("site-ops"), slug.clone(), score),
            Err(MemberBotReasonError::ScoreOutOfRange(score))
        );
    }
    assert!(matches!(
        MemberBotReason::parse_stored("no_namespace", 10),
        Err(MemberBotReasonError::NotNamespaced(_))
    ));
    assert!(matches!(
        MemberBotReason::parse_stored("Bad_Member:ok", 10),
        Err(MemberBotReasonError::MalformedMember(_))
    ));
    assert_eq!(
        SessionBotReason::parse_stored("unknown_core_reason", 10),
        None
    );
}
