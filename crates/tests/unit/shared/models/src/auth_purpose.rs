//! Purpose patterns: the grammar of an issuable-purpose allowlist entry and
//! what an allowlist admits.

use systemprompt_models::auth::{
    CORE_PURPOSE_FAMILIES, IssuablePurposes, MAX_PURPOSE_BYTES, PurposePattern, PurposePatternError,
};

fn allowlist(patterns: &[&str]) -> IssuablePurposes {
    IssuablePurposes::from_patterns(patterns).expect("patterns")
}

#[test]
fn a_wildcard_stands_for_exactly_one_non_empty_segment() {
    let farm = PurposePattern::parse("farm:*").expect("pattern");
    assert!(farm.matches("farm:tenant-a"));
    assert!(!farm.matches("farm:"));
    assert!(!farm.matches("farm"));
    assert!(!farm.matches("farm:a:b"));
    assert!(!farm.matches("FARM:tenant-a"));

    let workflow = PurposePattern::parse("workflow:*:write").expect("pattern");
    assert!(workflow.matches("workflow:def-1:write"));
    assert!(!workflow.matches("workflow:def-1"));
    assert!(!workflow.matches("workflow:def-1:read"));
    assert!(!workflow.matches("workflow::write"));
    assert!(!workflow.matches("workflow:def-1:write:extra"));
}

#[test]
fn a_literal_pattern_matches_only_itself() {
    let exact = PurposePattern::parse("sync:nightly").expect("pattern");
    assert!(exact.matches("sync:nightly"));
    assert!(!exact.matches("sync:hourly"));
}

#[test]
fn a_malformed_pattern_is_refused_with_its_reason() {
    let cases = [
        ("", PurposePatternError::Empty),
        ("*", PurposePatternError::LeadingWildcard),
        ("*:write", PurposePatternError::LeadingWildcard),
        ("farm:", PurposePatternError::EmptySegment),
        ("farm::write", PurposePatternError::EmptySegment),
        ("farm:ten*", PurposePatternError::PartialWildcard),
        ("farm: *", PurposePatternError::InvalidCharacter),
        ("farm:\n*", PurposePatternError::InvalidCharacter),
    ];
    for (pattern, expected) in cases {
        assert_eq!(PurposePattern::parse(pattern), Err(expected), "{pattern:?}");
    }
    let overlong = format!("farm:{}", "a".repeat(MAX_PURPOSE_BYTES));
    assert_eq!(
        PurposePattern::parse(&overlong),
        Err(PurposePatternError::TooLong)
    );
}

#[test]
fn a_core_capability_family_cannot_be_listed() {
    for family in CORE_PURPOSE_FAMILIES {
        for pattern in [family.to_owned(), format!("{family}:*")] {
            assert_eq!(
                PurposePattern::parse(&pattern),
                Err(PurposePatternError::CoreFamily(family.to_owned())),
                "{pattern:?}"
            );
        }
    }
    assert_eq!(
        IssuablePurposes::from_patterns(&["farm:*", "document_download:*"]),
        Err(PurposePatternError::CoreFamily(
            "document_download".to_owned()
        )),
        "one refused entry refuses the allowlist"
    );
}

#[test]
fn an_empty_allowlist_admits_nothing() {
    let none = IssuablePurposes::default();
    assert!(none.is_empty());
    assert!(!none.admits("farm:tenant-a"));
    assert!(!none.admits(""));
}

#[test]
fn an_allowlist_admits_what_any_entry_matches() {
    let listed = allowlist(&["farm:*", "workflow:*:write"]);
    assert!(listed.admits("farm:tenant-a"));
    assert!(listed.admits("workflow:def-1:write"));
    assert!(!listed.admits("workflow:def-1"));
    assert!(!listed.admits("document_download:doc-1@3"));
    assert!(!listed.admits("free text"));
}

#[test]
fn an_allowlist_refuses_whitespace_control_characters_and_overlong_values() {
    let listed = allowlist(&["farm:*"]);
    assert!(!listed.admits("farm:tenant a"));
    assert!(!listed.admits("farm:tenant\t"));
    assert!(!listed.admits("farm:tenant\u{0}"));

    let at_limit = format!("farm:{}", "a".repeat(MAX_PURPOSE_BYTES - "farm:".len()));
    assert!(listed.admits(&at_limit));
    assert!(!listed.admits(&format!("{at_limit}a")));
}
