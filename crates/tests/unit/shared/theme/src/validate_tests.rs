use systemprompt_theme::{
    AccentRole, ContrastPair, PairKind, Role, SchemeName, SurfaceRole, TextRole, contrast_pairs,
    measure, resolve, validate,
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
        PairKind::LargeText,
        PairKind::Icon,
        PairKind::Border,
        PairKind::Focus,
    ] {
        assert!(pairs.iter().any(|pair| pair.kind == kind), "{kind:?}");
    }
    assert!((PairKind::LargeText.threshold() - 3.0).abs() < f64::EPSILON);
    assert!((PairKind::Text.threshold() - 4.5).abs() < f64::EPSILON);
}

#[test]
fn large_text_pairs_cover_headings_and_the_brand_fill() {
    let large: Vec<_> = contrast_pairs()
        .into_iter()
        .filter(|pair| pair.kind == PairKind::LargeText)
        .collect();
    for level in [TextRole::Primary, TextRole::Accent] {
        let pair = (Role::Text(level), Role::Surface(SurfaceRole::Active));
        assert!(large.iter().any(|p| (p.fg, p.bg) == pair), "{level:?}");
    }
    for ground in [SurfaceRole::App, SurfaceRole::Panel] {
        let pair = (Role::Accent(AccentRole::Base), Role::Surface(ground));
        assert!(large.iter().any(|p| (p.fg, p.bg) == pair), "{ground:?}");
    }
    assert!(
        large
            .iter()
            .all(|p| (p.kind.threshold() - 3.0).abs() < f64::EPSILON)
    );
}

#[test]
fn the_fixture_accent_fill_passes_as_large_text_in_both_schemes() {
    let theme = resolve(&fixture()).expect("resolves");
    for scheme in [SchemeName::Light, SchemeName::Dark] {
        let pair = ContrastPair {
            fg: Role::Accent(AccentRole::Base),
            bg: Role::Surface(SurfaceRole::App),
            kind: PairKind::LargeText,
        };
        let ratio = measure(theme.scheme(scheme), pair);
        assert!(ratio >= 3.0, "{scheme}: {ratio}");
        assert!(
            !validate(&theme)
                .iter()
                .any(|v| v.scheme == scheme && v.pair == pair)
        );
    }
}

#[test]
fn a_heading_below_three_to_one_names_the_large_text_pair() {
    let mut value = fixture_value();
    value["schemes"]["dark"]["text"]["primary"] = serde_json::json!({ "oklch": [0.3, 0, 0] });
    let violations = validate(&resolve(&from_value(value).expect("parses")).expect("resolves"));
    let large: Vec<_> = violations
        .iter()
        .filter(|v| {
            v.pair.kind == PairKind::LargeText && v.pair.fg == Role::Text(TextRole::Primary)
        })
        .collect();
    assert!(!large.is_empty());
    for violation in &large {
        assert_eq!(violation.scheme, SchemeName::Dark);
        assert!((violation.threshold - 3.0).abs() < f64::EPSILON);
        assert!(violation.ratio < violation.threshold);
        let message = violation.to_string();
        assert!(
            message.starts_with("dark: text.primary on surface.active"),
            "{message}"
        );
        assert!(message.contains("needs 3 (LargeText)"), "{message}");
    }
}
