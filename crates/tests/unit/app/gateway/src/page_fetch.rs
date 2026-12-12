//! The page fetch the instance relays for a sandboxed caller: every
//! destination its outbound policy refuses is refused before a request is
//! sent (private, loopback, link-local, CGNAT, unique-local, unspecified,
//! multicast, the metadata address, IPv4-mapped IPv6 and non-http(s)
//! schemes), a redirect comes back unfollowed so its target is judged as a
//! new fetch, and a page comes back with its status, type and body.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use systemprompt_gateway::page_fetch::{PageFetchPolicy, bounded_timeout, fetch_page, page_client};
use systemprompt_models::net::{
    FETCH_MAX_BYTES, FETCH_MAX_TIMEOUT, LoopbackPolicy, RelayedFetchReply, RelayedFetchRequest,
    validate_outbound_url,
};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn policy(trusted: &[&str]) -> PageFetchPolicy {
    PageFetchPolicy {
        trusted_hosts: trusted.iter().map(|host| (*host).to_owned()).collect(),
        user_agent: "page-fetch-tests".to_owned(),
    }
}

fn asked(url: &str) -> RelayedFetchRequest {
    RelayedFetchRequest {
        url: url.to_owned(),
        accept: "text/html".to_owned(),
        timeout_secs: 5,
    }
}

async fn reply_for(trusted: &[&str], url: &str) -> RelayedFetchReply {
    let client = page_client(&policy(trusted)).expect("client");
    fetch_page(&client, &asked(url)).await
}

#[tokio::test]
async fn every_internal_destination_is_refused_before_a_request() {
    for url in [
        "https://10.0.0.1/",
        "https://172.16.0.1/",
        "https://192.168.1.1/",
        "https://127.0.0.1/",
        "https://localhost/",
        "https://169.254.169.254/latest/meta-data/",
        "https://100.64.0.1/",
        "https://0.0.0.0/",
        "https://224.0.0.1/",
        "https://[::1]/",
        "https://[::]/",
        "https://[fe80::1]/",
        "https://[fc00::1]/",
        "https://[fd00:ec2::254]/",
        "https://[ff02::1]/",
        "https://[::ffff:127.0.0.1]/",
        "https://[::ffff:10.0.0.1]/",
        "https://[::ffff:169.254.169.254]/",
        "https://[64:ff9b::a9fe:a9fe]/",
    ] {
        let reply = reply_for(&[], url).await;
        assert!(
            matches!(reply, RelayedFetchReply::Refused { .. }),
            "{url} was not refused: {reply:?}"
        );
    }
}

#[tokio::test]
async fn a_scheme_other_than_https_is_refused() {
    for url in [
        "file:///etc/passwd",
        "ftp://example.org/file",
        "gopher://example.org/",
        "http://example.org/",
    ] {
        let reply = reply_for(&[], url).await;
        assert!(
            matches!(reply, RelayedFetchReply::Refused { .. }),
            "{url} was not refused: {reply:?}"
        );
    }
}

#[test]
fn a_public_address_passes_the_guard() {
    for url in [
        "https://93.184.216.34/",
        "https://[2606:4700:4700::1111]/",
        "https://example.org/page",
    ] {
        assert!(
            validate_outbound_url(url, LoopbackPolicy::Deny).is_ok(),
            "{url} was refused"
        );
    }
    let client = page_client(&policy(&[])).expect("client");
    assert!(client.get("https://93.184.216.34/").is_ok());
}

#[test]
fn the_timeout_is_bounded() {
    assert_eq!(bounded_timeout(0).as_secs(), 1);
    assert_eq!(bounded_timeout(10_000), FETCH_MAX_TIMEOUT);
}

#[tokio::test]
async fn a_redirect_comes_back_unfollowed_and_its_private_target_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/hop"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", "https://10.0.0.1/admin"),
        )
        .mount(&server)
        .await;
    let reply = reply_for(&["127.0.0.1"], &format!("{}/hop", server.uri())).await;
    let RelayedFetchReply::Redirect { location } = reply else {
        panic!("the redirect was followed or failed: {reply:?}");
    };
    assert_eq!(location, "https://10.0.0.1/admin");
    let next = reply_for(&["127.0.0.1"], &location).await;
    assert!(
        matches!(next, RelayedFetchReply::Refused { .. }),
        "the redirect target was not refused: {next:?}"
    );
}

#[tokio::test]
async fn a_page_comes_back_with_its_status_type_and_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/page"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html; charset=utf-8")
                .set_body_string("<p>hi</p>"),
        )
        .mount(&server)
        .await;
    let reply = reply_for(&["127.0.0.1"], &format!("{}/page", server.uri())).await;
    let RelayedFetchReply::Page {
        status,
        content_type,
        body,
        ..
    } = reply
    else {
        panic!("no page: {reply:?}");
    };
    assert_eq!(status, 200);
    assert_eq!(content_type, "text/html; charset=utf-8");
    assert_eq!(BASE64.decode(body).unwrap(), b"<p>hi</p>");
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/big"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b'a'; FETCH_MAX_BYTES + 1]))
        .mount(&server)
        .await;
    let reply = reply_for(&["127.0.0.1"], &format!("{}/big", server.uri())).await;
    assert!(
        matches!(reply, RelayedFetchReply::Refused { .. }),
        "an oversized body was not refused: {reply:?}"
    );
}
