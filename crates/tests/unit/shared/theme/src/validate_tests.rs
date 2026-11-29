use systemprompt_harness::theme::{
    PairKind, Role, SchemeName, TextRole, contrast_pairs, resolve, validate,
};

use super::fixture::{fixture, fixture_value, from_value};

#[test]
fn the_fixture_validates_clean_in_both_schemes() {
    let violations = validate(&resolve(&fixture()).expect("resolves"));
    let listed: Vec<String> = violations.iter().map(ToString::to_string).collect();
    assert!(violations.is_empty(), "{}", listed.join("\n"));
}

#[test]
fn lowering_text_contrast_names_the_failing_pair() {
    let mut value = fixture_value();
    value["schemes"]["light"]["text"]["muted"] = serde_json::json!({ "oklch": [0.75, 0, 0] });
    let violations = validate(&resolve(&from_value(value).expect("parses")).expect("resolves"));
    let muted: Vec<_> = violations
        .iter()
        .filter(|v| v.pair.fg == Role::Text(TextRole::Muted))
        .collect();
    assert!(!muted.is_empty());
    for violation in &muted {
        assert_eq!(violation.scheme, SchemeName::Light);
        assert!((violation.threshold - 4.5).abs() < f64::EPSILON);
        assert!(violation.ratio < violation.threshold);
    }
    let message = muted[0].to_string();
    assert!(message.starts_with("light: text.muted on "), "{message}");
    assert!(message.contains("needs 4.5"), "{message}");
}

#[test]
fn the_pair_table_covers_every_threshold_class() {
    let pairs = contrast_pairs();
    for kind in [
        PairKind::Text,
        PairKind::Icon,
        PairKind::Border,
        PairKind::Focus,
    ] {
        assert!(pairs.iter().any(|pair| pair.kind == kind), "{kind:?}");
    }
    assert!((PairKind::LargeText.threshold() - 3.0).abs() < f64::EPSILON);
    assert!((PairKind::Text.threshold() - 4.5).abs() < f64::EPSILON);
}
