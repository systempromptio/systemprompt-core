//! Which addresses `InstanceAddress::parse` admits, and the origin it keeps.

use systemprompt_mobile::{CleartextPolicy, InstanceAddress, MobileError};

fn release() -> CleartextPolicy {
    CleartextPolicy::default()
}

fn debug() -> CleartextPolicy {
    CleartextPolicy {
        allowed_hosts: vec![
            "localhost".to_owned(),
            "127.0.0.1".to_owned(),
            "10.0.2.2".to_owned(),
            "::1".to_owned(),
        ],
    }
}

fn origin(input: &str) -> String {
    InstanceAddress::parse(input, &release())
        .expect("an instance address")
        .as_str()
        .to_owned()
}

#[test]
fn https_origin_is_kept_without_a_trailing_slash() {
    assert_eq!(
        origin("https://demo.systemprompt.io/"),
        "https://demo.systemprompt.io"
    );
    assert_eq!(
        origin("  https://demo.systemprompt.io  "),
        "https://demo.systemprompt.io"
    );
    assert_eq!(
        origin("https://demo.systemprompt.io:8443"),
        "https://demo.systemprompt.io:8443"
    );
}

#[test]
fn plain_http_is_admitted_only_for_the_hosts_the_policy_lists() {
    for listed in [
        "http://localhost:8080",
        "http://127.0.0.1:8080",
        "http://10.0.2.2:8080",
        "http://[::1]:8080",
    ] {
        assert!(InstanceAddress::parse(listed, &debug()).is_ok(), "{listed}");
        assert_eq!(
            InstanceAddress::parse(listed, &release()),
            Err(MobileError::CleartextRefused),
            "a release policy refuses {listed}"
        );
    }
    for unlisted in [
        "http://192.168.1.20:8080",
        "http://demo.systemprompt.io",
        "http://8.8.8.8",
    ] {
        assert_eq!(
            InstanceAddress::parse(unlisted, &debug()),
            Err(MobileError::CleartextRefused),
            "{unlisted}"
        );
    }
}

#[test]
fn anything_beyond_an_origin_is_refused() {
    for input in [
        "",
        "demo.systemprompt.io",
        "ftp://demo.systemprompt.io",
        "https://user@demo.systemprompt.io",
        "https://user:secret@demo.systemprompt.io",
        "https://demo.systemprompt.io/admin",
        "https://demo.systemprompt.io/?next=1",
        "https://demo.systemprompt.io/#top",
        "https://",
    ] {
        assert_eq!(
            InstanceAddress::parse(input, &debug()),
            Err(MobileError::InvalidAddress),
            "{input:?}"
        );
    }
}

#[test]
fn join_appends_a_path_to_the_origin() {
    let address = InstanceAddress::parse("https://demo.systemprompt.io/", &release())
        .expect("an instance address");
    assert_eq!(
        address.join("/v1/bridge/download/android"),
        "https://demo.systemprompt.io/v1/bridge/download/android"
    );
}
