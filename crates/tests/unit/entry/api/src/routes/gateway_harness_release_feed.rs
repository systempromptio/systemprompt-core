//! The harness release feed: the bridge feed's resolution over `harness-v`
//! tags, a release channel resolved and cached apart from the default feed,
//! a forced refresh, the window and pins, and the release notes a manifest
//! carries, cut to their limit on a character boundary.

use axum::http::StatusCode;
use systemprompt_gateway::surface::views::BridgeReleaseSource;
use systemprompt_gateway_entry::http::bridge::release::{
    ChannelRead, NOTES_LIMIT, ReleaseError, ReleaseFeed, release_notes,
};
use systemprompt_manifest::services::{BridgeReleasesSpec, HarnessReleasesSpec};
use systemprompt_test_fixtures::ensure_test_secrets_bootstrap;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const STABLE_DIGEST: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const CANARY_DIGEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const ASSET: &str = "systemprompt-harness-linux-x86_64.tar.gz";
const PLATFORM: &str = "linux-x86_64";
const RELEASES: &str = "/repos/systempromptio/harness/releases";

fn secrets() -> BridgeReleaseSource {
    BridgeReleaseSource::new(ensure_test_secrets_bootstrap())
}

fn harness(server: &MockServer, extra: serde_json::Value) -> HarnessReleasesSpec {
    let mut spec = serde_json::json!({
        "repo": "systempromptio/harness",
        "api_base": server.uri(),
        "assets": { "linux-x86_64": ASSET },
        "channels": { "canary": { "tag_prefix": "harness-canary-v" } },
    });
    if let (Some(base), Some(more)) = (spec.as_object_mut(), extra.as_object()) {
        base.extend(more.clone());
    }
    serde_json::from_value(spec).expect("harness spec parses")
}

fn feed_of(spec: &HarnessReleasesSpec, channel: Option<&str>) -> BridgeReleasesSpec {
    spec.release_feed(channel).expect("the channel is declared")
}

fn release(server: &MockServer, tag: &str, body: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "tag_name": tag,
        "html_url": format!("https://example.test/{tag}"),
        "body": body,
        "draft": false,
        "prerelease": false,
        "assets": [
            { "name": ASSET, "url": format!("https://example.test/{tag}/asset"), "size": 2048 },
            { "name": "SHA256SUMS", "url": format!("{}/sums/{tag}", server.uri()), "size": 128 }
        ]
    })
}

async fn mount_sums(server: &MockServer, tag: &str, digest: &str) {
    Mock::given(method("GET"))
        .and(path(format!("/sums/{tag}")))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{digest}  {ASSET}\n")))
        .mount(server)
        .await;
}

async fn mount_list(server: &MockServer, releases: serde_json::Value) {
    Mock::given(method("GET"))
        .and(path(RELEASES))
        .respond_with(ResponseTemplate::new(200).set_body_json(releases))
        .mount(server)
        .await;
}

#[tokio::test]
async fn the_default_feed_resolves_the_newest_harness_tag_with_its_notes() {
    let server = MockServer::start().await;
    mount_list(
        &server,
        serde_json::json!([
            release(
                &server,
                "harness-v0.80.0",
                Some("## What's new\n\n- Faster start\n\n")
            ),
            release(&server, "harness-canary-v0.80.2", None),
            release(&server, "bridge-v0.85.0", None),
        ]),
    )
    .await;
    mount_sums(&server, "harness-v0.80.0", STABLE_DIGEST).await;
    let spec = harness(&server, serde_json::json!({}));

    let resolved = ReleaseFeed::new()
        .expect("the feed builds")
        .resolve_channel(
            &feed_of(&spec, None),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(None),
        )
        .await
        .expect("the default feed resolves");

    assert_eq!(resolved.manifest.version, "0.80.0");
    assert_eq!(resolved.manifest.sha256, STABLE_DIGEST);
    assert_eq!(resolved.manifest.size, 2048);
    assert_eq!(
        resolved.manifest.notes.as_deref(),
        Some("## What's new\n\n- Faster start")
    );
    assert_eq!(
        resolved.manifest.notes_url.as_deref(),
        Some("https://example.test/harness-v0.80.0")
    );
}

#[tokio::test]
async fn a_channel_resolves_its_own_prefix_and_is_cached_apart_from_the_default() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(RELEASES))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            release(&server, "harness-v0.80.0", None),
            release(&server, "harness-canary-v0.80.2", Some("canary notes")),
        ])))
        .expect(2)
        .mount(&server)
        .await;
    mount_sums(&server, "harness-v0.80.0", STABLE_DIGEST).await;
    mount_sums(&server, "harness-canary-v0.80.2", CANARY_DIGEST).await;
    let spec = harness(&server, serde_json::json!({}));
    let feed = ReleaseFeed::new().expect("the feed builds");

    let stable = feed
        .resolve_channel(
            &feed_of(&spec, None),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(None),
        )
        .await
        .expect("default");
    let canary = feed
        .resolve_channel(
            &feed_of(&spec, Some("canary")),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(Some("canary")),
        )
        .await
        .expect("canary");
    let stable_again = feed
        .resolve_channel(
            &feed_of(&spec, None),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(None),
        )
        .await
        .expect("default, cached");

    assert_eq!(stable.manifest.version, "0.80.0");
    assert_eq!(canary.manifest.version, "0.80.2");
    assert_eq!(canary.manifest.sha256, CANARY_DIGEST);
    assert_eq!(canary.manifest.notes.as_deref(), Some("canary notes"));
    assert_eq!(stable_again.manifest.version, "0.80.0");
    assert_eq!(stable_again.manifest.sha256, STABLE_DIGEST);
}

#[tokio::test]
async fn a_channel_pin_fetches_that_tag_under_the_default_prefix() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{RELEASES}/tags/harness-v0.79.0")))
        .respond_with(ResponseTemplate::new(200).set_body_json(release(
            &server,
            "harness-v0.79.0",
            Some("held"),
        )))
        .mount(&server)
        .await;
    mount_sums(&server, "harness-v0.79.0", STABLE_DIGEST).await;
    let spec = harness(
        &server,
        serde_json::json!({ "channels": { "hold": { "pinned_version": "0.79.0" } } }),
    );

    let held = ReleaseFeed::new()
        .expect("the feed builds")
        .resolve_channel(
            &feed_of(&spec, Some("hold")),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(Some("hold")),
        )
        .await
        .expect("the pinned release resolves");

    assert_eq!(held.manifest.version, "0.79.0");
    assert_eq!(held.manifest.notes.as_deref(), Some("held"));
}

#[tokio::test]
async fn the_window_bounds_the_default_feed() {
    let server = MockServer::start().await;
    mount_list(
        &server,
        serde_json::json!([
            release(&server, "harness-v0.80.0", None),
            release(&server, "harness-v0.79.3", None),
        ]),
    )
    .await;
    mount_sums(&server, "harness-v0.79.3", STABLE_DIGEST).await;
    let spec = harness(&server, serde_json::json!({ "max_version": "0.79.9" }));

    let resolved = ReleaseFeed::new()
        .expect("the feed builds")
        .resolve_channel(
            &feed_of(&spec, None),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(None),
        )
        .await
        .expect("a release inside the window resolves");

    assert_eq!(resolved.manifest.version, "0.79.3");
}

#[tokio::test]
async fn a_platform_the_section_does_not_publish_is_a_not_found() {
    let server = MockServer::start().await;
    let spec = harness(&server, serde_json::json!({}));

    let error = ReleaseFeed::new()
        .expect("the feed builds")
        .resolve_channel(
            &feed_of(&spec, None),
            &secrets(),
            "windows",
            ChannelRead::cached(None),
        )
        .await
        .expect_err("no windows asset");

    assert!(
        matches!(error, ReleaseError::UnknownPlatform { ref platform } if platform == "windows"),
        "{error:?}"
    );
    assert_eq!(error.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_forced_refresh_reads_past_the_cache() {
    let server = MockServer::start().await;
    mount_list(
        &server,
        serde_json::json!([release(&server, "harness-v0.80.0", None)]),
    )
    .await;
    mount_sums(&server, "harness-v0.80.0", STABLE_DIGEST).await;
    let spec = harness(&server, serde_json::json!({}));
    let feed = ReleaseFeed::new().expect("the feed builds");
    let default = feed_of(&spec, None);
    feed.resolve_channel(&default, &secrets(), PLATFORM, ChannelRead::cached(None))
        .await
        .expect("first");

    server.reset().await;
    mount_list(
        &server,
        serde_json::json!([release(&server, "harness-v0.80.1", None)]),
    )
    .await;
    mount_sums(&server, "harness-v0.80.1", CANARY_DIGEST).await;

    let cached = feed
        .resolve_channel(&default, &secrets(), PLATFORM, ChannelRead::cached(None))
        .await
        .expect("cached");
    let fresh = feed
        .resolve_channel(&default, &secrets(), PLATFORM, ChannelRead::fresh(None))
        .await
        .expect("refreshed");

    assert_eq!(cached.manifest.version, "0.80.0");
    assert_eq!(fresh.manifest.version, "0.80.1");
    assert_eq!(fresh.manifest.sha256, CANARY_DIGEST);
}

#[tokio::test]
async fn a_long_release_body_is_cut_to_the_notes_limit_in_the_manifest() {
    let server = MockServer::start().await;
    let body = "x".repeat(NOTES_LIMIT * 2);
    mount_list(
        &server,
        serde_json::json!([release(&server, "harness-v0.80.0", Some(&body))]),
    )
    .await;
    mount_sums(&server, "harness-v0.80.0", STABLE_DIGEST).await;
    let spec = harness(&server, serde_json::json!({}));

    let resolved = ReleaseFeed::new()
        .expect("the feed builds")
        .resolve_channel(
            &feed_of(&spec, None),
            &secrets(),
            PLATFORM,
            ChannelRead::cached(None),
        )
        .await
        .expect("resolves");

    assert_eq!(
        resolved.manifest.notes.as_deref().map(str::len),
        Some(NOTES_LIMIT)
    );
}

#[test]
fn notes_are_absent_when_the_body_is_missing_or_blank() {
    assert_eq!(release_notes(None), None);
    assert_eq!(release_notes(Some("")), None);
    assert_eq!(release_notes(Some("  \n\t ")), None);
}

#[test]
fn notes_are_trimmed_and_otherwise_kept_whole() {
    assert_eq!(
        release_notes(Some("\n## Fixes\n- one\n\n")).as_deref(),
        Some("## Fixes\n- one")
    );
    let exact = "a".repeat(NOTES_LIMIT);
    assert_eq!(release_notes(Some(&exact)), Some(exact));
}

#[test]
fn notes_over_the_limit_are_cut_on_a_character_boundary() {
    let wide = format!("a{}", "\u{e9}".repeat(NOTES_LIMIT));
    let cut = release_notes(Some(&wide)).expect("notes kept");
    assert!(cut.len() <= NOTES_LIMIT, "{}", cut.len());
    assert_eq!(cut.len(), NOTES_LIMIT - 1);
    assert!(cut.ends_with('\u{e9}'));
    assert!(wide.starts_with(&cut));
}
