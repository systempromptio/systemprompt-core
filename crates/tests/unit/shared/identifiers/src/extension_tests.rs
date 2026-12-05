use systemprompt_identifiers::{DbValue, ExtensionId, ToDbValue, extension_id};

#[test]
fn extension_id_new_keeps_value() {
    let id = ExtensionId::new("users");
    assert_eq!(id.as_str(), "users");
    assert_eq!(id.to_string(), "users");
}

#[test]
fn extension_id_try_new_and_parse_agree() {
    let a = ExtensionId::try_new("managed_resources").unwrap();
    let b: ExtensionId = "managed_resources".parse().unwrap();
    assert_eq!(a, b);
}

#[test]
fn extension_id_rejects_blank() {
    ExtensionId::try_new("").unwrap_err();
    ExtensionId::try_new("   ").unwrap_err();
    "".parse::<ExtensionId>().unwrap_err();
    serde_json::from_str::<ExtensionId>("\"\"").unwrap_err();
}

#[test]
fn extension_id_serde_transparent() {
    let id = ExtensionId::new("content");
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, "\"content\"");
    let back: ExtensionId = serde_json::from_str(&json).unwrap();
    assert_eq!(back, id);
}

#[test]
fn extension_id_to_db_value() {
    let id = ExtensionId::new("ai");
    assert!(matches!(id.to_db_value(), DbValue::String(ref s) if s == "ai"));
}

#[test]
fn the_macro_matches_try_new() {
    const DRIVE: ExtensionId = extension_id!("drive");
    assert_eq!(DRIVE, ExtensionId::try_new("drive").unwrap());
    assert_eq!(extension_id!("sp-slack").to_string(), "sp-slack");
}

#[test]
fn ids_order_by_their_text() {
    let mut ids = [
        extension_id!("drive"),
        extension_id!("brain"),
        extension_id!("slack"),
    ];
    ids.sort();
    let names: Vec<_> = ids.iter().map(ExtensionId::as_str).collect();
    assert_eq!(names, ["brain", "drive", "slack"]);
}

#[test]
fn well_formed_slugs_parse() {
    for value in ["drive", "brain", "a", "sp-slack", "x2", "notifications-v2"] {
        assert!(ExtensionId::is_slug(value));
        assert_eq!(ExtensionId::try_new_slug(value).unwrap().as_str(), value);
    }
}

#[test]
fn malformed_slugs_are_refused() {
    let too_long = "a".repeat(ExtensionId::MAX_SLUG_LEN + 1);
    for value in [
        "",
        "Drive",
        "2fa",
        "-drive",
        "drive-",
        "dr--ive",
        "dr ive",
        "drive_ui",
        "../x",
        "a/b",
        "a\u{7}b",
        "a\nb",
        too_long.as_str(),
    ] {
        assert!(!ExtensionId::is_slug(value), "{value:?}");
        let error = ExtensionId::try_new_slug(value).unwrap_err();
        assert!(
            error.to_string().contains("kebab-case"),
            "{value:?}: {error}"
        );
    }
}

#[test]
fn the_longest_slug_is_accepted() {
    let longest = "a".repeat(ExtensionId::MAX_SLUG_LEN);
    assert!(ExtensionId::try_new_slug(longest).is_ok());
}

#[test]
fn a_literal_is_checked_before_it_becomes_an_id() {
    assert!(!ExtensionId::is_slug("Not-Valid"));
}

#[test]
fn a_registry_id_keeps_the_non_blank_rule() {
    assert!(ExtensionId::try_new("agent_runs").is_ok());
    assert!(!ExtensionId::is_slug("agent_runs"));
}
