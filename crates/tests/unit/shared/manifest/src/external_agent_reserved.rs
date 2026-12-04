//! An external agent may declare a host-owned host under any host id except a
//! reserved word: a non-host client kind or execution source, or `cowork`.

use std::collections::HashMap;

use systemprompt_identifiers::ExternalAgentId;
use systemprompt_manifest::services::ExternalAgentConfig;
use systemprompt_manifest::services::external_agent::validate_catalog;

fn host_owned(key: &str) -> HashMap<ExternalAgentId, ExternalAgentConfig> {
    let yaml = format!(
        "{key}:\n  id: {key}\n  display_name: Fixture\n  kind: desktop_app\n  enabled: true\n  host_owned:\n    product: fixture\n"
    );
    serde_yaml::from_str(&yaml).unwrap()
}

#[test]
fn a_reserved_word_cannot_name_a_host_owned_host() {
    for key in [
        "pi", "other", "internal", "unknown", "proxy", "gateway", "cowork",
    ] {
        let error = validate_catalog(&host_owned(key)).unwrap_err();
        assert!(error.to_string().contains("reserved"), "{key}: {error}");
    }
}

#[test]
fn an_unreserved_host_id_names_a_host_owned_host() {
    validate_catalog(&host_owned("fixture_host")).unwrap();
}
