//! `gateway.harness_releases`: absent by default, the bridge feed's shape with
//! its own default tag prefix and named channels, each projected onto the
//! spec the gateway's feed resolves, and refused with harness-named errors
//! where the bridge's section would be.

use systemprompt_manifest::services::gateway::GatewayProfileError;
use systemprompt_manifest::services::{GatewayConfig, GatewayConfigSpec};

const BASE: &str = "harness_releases:\n  repo: systempromptio/harness\n  assets:\n    \
                    linux-x86_64: harness-linux-x86_64.tar.gz\n";

fn parse(yaml: &str) -> Result<GatewayConfigSpec, serde_yaml::Error> {
    serde_yaml::from_str::<GatewayConfigSpec>(yaml)
}

fn gateway(extra: &str) -> GatewayConfig {
    parse(&format!("{BASE}{extra}"))
        .expect("gateway spec parses")
        .resolve()
}

#[test]
fn a_gateway_without_the_section_has_no_harness_feed_and_keeps_its_bridge_feed() {
    let config = parse("bridge_releases:\n  repo: systempromptio/bridge\n")
        .expect("gateway spec parses")
        .resolve();
    config.validate().expect("validates");
    assert!(config.harness_releases.is_none());
    assert_eq!(
        config
            .bridge_releases
            .expect("bridge feed present")
            .tag_prefix,
        "bridge-v"
    );
}

#[test]
fn the_default_feed_uses_the_harness_tag_prefix_and_the_shared_fields() {
    let config = gateway("  min_version: 0.80.0\n");
    config.validate().expect("validates");
    let releases = config.harness_releases.expect("section present");
    let feed = releases.release_feed(None).expect("the default feed");
    assert_eq!(feed.tag_prefix, "harness-v");
    assert_eq!(feed.repo, "systempromptio/harness");
    assert_eq!(
        feed.assets.get("linux-x86_64").map(String::as_str),
        Some("harness-linux-x86_64.tar.gz")
    );
    assert_eq!(feed.min_version, Some(semver::Version::new(0, 80, 0)));
}

#[test]
fn a_channel_replaces_the_prefix_and_does_not_inherit_the_default_pin() {
    let config = gateway(
        "  pinned_version: 0.80.0\n  channels:\n    canary:\n      tag_prefix: \
         harness-canary-v\n    hold:\n      pinned_version: 0.79.0\n",
    );
    config.validate().expect("validates");
    let releases = config.harness_releases.expect("section present");

    let canary = releases.release_feed(Some("canary")).expect("canary");
    assert_eq!(canary.tag_prefix, "harness-canary-v");
    assert_eq!(canary.pinned_version, None);
    assert_eq!(canary.repo, "systempromptio/harness");

    let hold = releases.release_feed(Some("hold")).expect("hold");
    assert_eq!(hold.tag_prefix, "harness-v");
    assert_eq!(hold.pinned_version.as_deref(), Some("0.79.0"));

    assert!(releases.release_feed(Some("beta")).is_none());
    assert_eq!(
        releases
            .release_feed(None)
            .expect("default")
            .pinned_version
            .as_deref(),
        Some("0.80.0")
    );
}

#[test]
fn unknown_keys_are_refused_in_the_section_and_in_a_channel() {
    assert!(parse(&format!("{BASE}  colour: red\n")).is_err());
    assert!(
        parse(&format!(
            "{BASE}  channels:\n    canary:\n      colour: red\n"
        ))
        .is_err()
    );
}

#[test]
fn the_section_round_trips_through_the_runtime_config() {
    let config = gateway("  channels:\n    canary:\n      tag_prefix: harness-canary-v\n");
    let reparsed = config
        .to_spec()
        .harness_releases
        .expect("section survives to_spec");
    assert_eq!(reparsed.tag_prefix, "harness-v");
    assert_eq!(
        reparsed
            .channels
            .get("canary")
            .and_then(|c| c.tag_prefix.as_deref()),
        Some("harness-canary-v")
    );
}

#[test]
fn an_inverted_window_is_refused_as_a_harness_error() {
    let error = gateway("  min_version: 0.81.0\n  max_version: 0.80.0\n")
        .validate()
        .expect_err("inverted window");
    assert!(
        matches!(
            error,
            GatewayProfileError::HarnessVersionWindowInverted { .. }
        ),
        "{error:?}"
    );
}

#[test]
fn a_window_bound_with_build_metadata_is_refused_as_a_harness_error() {
    let error = gateway("  max_version: 0.80.0+build.1\n")
        .validate()
        .expect_err("build metadata");
    assert!(
        matches!(
            error,
            GatewayProfileError::HarnessVersionBuildMetadata {
                field: "max_version",
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_default_pin_outside_the_window_is_refused() {
    let error = gateway("  max_version: 0.80.0\n  pinned_version: 0.81.0\n")
        .validate()
        .expect_err("pin outside window");
    assert!(
        matches!(
            error,
            GatewayProfileError::HarnessPinnedVersionOutsideWindow { ref field, .. }
                if field == "pinned_version"
        ),
        "{error:?}"
    );
}

#[test]
fn a_channel_pin_that_is_not_semver_names_its_channel() {
    let error = gateway("  channels:\n    hold:\n      pinned_version: latest\n")
        .validate()
        .expect_err("invalid channel pin");
    assert!(
        matches!(
            error,
            GatewayProfileError::HarnessPinnedVersionInvalid { ref field, ref value, .. }
                if field == "channels.hold.pinned_version" && value == "latest"
        ),
        "{error:?}"
    );
}

#[test]
fn a_channel_pin_outside_the_window_is_refused() {
    let error =
        gateway("  min_version: 0.80.0\n  channels:\n    hold:\n      pinned_version: 0.79.0\n")
            .validate()
            .expect_err("channel pin outside window");
    assert!(
        matches!(
            error,
            GatewayProfileError::HarnessPinnedVersionOutsideWindow { ref field, .. }
                if field == "channels.hold.pinned_version"
        ),
        "{error:?}"
    );
}

#[test]
fn a_channel_name_outside_the_query_safe_alphabet_is_refused() {
    for name in ["Canary", "can ary", "canary@1", "\"\""] {
        let error = gateway(&format!(
            "  channels:\n    {name}:\n      tag_prefix: harness-canary-v\n"
        ))
        .validate()
        .expect_err(name);
        assert!(
            matches!(error, GatewayProfileError::HarnessChannelNameInvalid { .. }),
            "{name}: {error:?}"
        );
    }
}

#[test]
fn a_channel_that_sets_nothing_is_refused() {
    let error = gateway("  channels:\n    canary: {}\n")
        .validate()
        .expect_err("empty channel");
    assert!(
        matches!(
            error,
            GatewayProfileError::HarnessChannelEmpty { ref channel } if channel == "canary"
        ),
        "{error:?}"
    );
}

#[test]
fn a_harness_token_secret_is_reported_when_unresolved_and_a_built_in_one_is_refused() {
    let config = gateway("  token_secret: harness_release_token\n");
    config.validate().expect("a custom secret validates");
    assert_eq!(
        config.unresolved_secret_refs(|_| false),
        ["harness_releases.token_secret=harness_release_token"]
    );
    assert!(config.unresolved_secret_refs(|_| true).is_empty());

    let refused = gateway("  token_secret: signing_key_pem\n").validate();
    assert!(
        matches!(refused, Err(GatewayProfileError::BuiltInSecretRef(_))),
        "{refused:?}"
    );
}

#[test]
fn bridge_validation_keeps_its_own_variants() {
    let error = parse(
        "bridge_releases:\n  repo: systempromptio/bridge\n  min_version: 0.81.0\n  \
         max_version: 0.80.0\n",
    )
    .expect("parses")
    .resolve()
    .validate()
    .expect_err("inverted window");
    assert!(
        matches!(
            error,
            GatewayProfileError::BridgeVersionWindowInverted { .. }
        ),
        "{error:?}"
    );
}
