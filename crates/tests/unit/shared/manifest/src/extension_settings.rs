//! `extensions.settings` gives a member an opaque settings value; absent, it
//! is empty, and an unknown key under `extensions` is still refused.

use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::ExtensionsConfig;

fn extensions(yaml: &str) -> Result<ExtensionsConfig, String> {
    serde_yaml::from_str(yaml).map_err(|e| e.to_string())
}

#[test]
fn a_member_reads_its_own_settings_and_another_member_none() {
    let config = extensions("settings:\n  programs:\n    follow_schedules: true\n")
        .expect("the settings parse");
    let settings = config
        .settings_of(&ExtensionId::new("programs"))
        .expect("programs has settings");
    assert_eq!(settings, &serde_json::json!({"follow_schedules": true}));
    assert!(config.settings_of(&ExtensionId::new("other")).is_none());
}

#[test]
fn absent_settings_are_empty_and_not_written() {
    let config = extensions("disabled: []\n").expect("parses");
    assert!(config.settings.is_empty());
    let written = serde_yaml::to_string(&config).expect("serialises");
    assert!(!written.contains("settings"), "{written}");
}

#[test]
fn an_unknown_key_under_extensions_is_refused() {
    assert!(extensions("setting:\n  programs: {}\n").is_err());
}
