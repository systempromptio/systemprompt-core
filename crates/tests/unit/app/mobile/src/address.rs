//! Which addresses `InstanceAddress::parse` admits, and the origin it keeps.

use systemprompt_mobile::{
    AppBuild, CleartextPolicy, CleartextPolicyFault, DebugCleartextHosts, InstanceAddress,
    MobileError,
};

fn release() -> DebugCleartextHosts {
    CleartextPolicy {
        build: AppBuild::Release,
        debug_hosts: Vec::new(),
    }
    .declared()
    .expect("a release policy")
}

fn debug() -> DebugCleartextHosts {
    CleartextPolicy {
        build: AppBuild::Debug,
        debug_hosts: vec!["10.0.2.2".to_owned()],
    }
    .declared()
    .expect("a debug policy")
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
fn plain_http_reaches_loopback_under_every_policy() {
    for loopback in [
        "http://localhost:8080",
        "http://127.0.0.1:8080",
        "http://[::1]:8080",
    ] {
        assert!(
            InstanceAddress::parse(loopback, &release()).is_ok(),
            "{loopback}"
        );
        assert!(
            InstanceAddress::parse(loopback, &debug()).is_ok(),
            "{loopback}"
        );
    }
}

#[test]
fn a_declared_debug_host_is_admitted_and_no_other() {
    assert_eq!(
        InstanceAddress::parse("http://10.0.2.2:8080", &debug())
            .expect("a declared host")
            .as_str(),
        "http://10.0.2.2:8080"
    );
    assert_eq!(
        InstanceAddress::parse("http://10.0.2.2:8080", &release()),
        Err(MobileError::CleartextRefused),
        "a release policy refuses the emulator host"
    );
    for undeclared in [
        "http://192.168.1.20:8080",
        "http://demo.systemprompt.io",
        "http://8.8.8.8",
    ] {
        assert_eq!(
            InstanceAddress::parse(undeclared, &debug()),
            Err(MobileError::CleartextRefused),
            "{undeclared}"
        );
    }
}

#[test]
fn a_release_build_that_declares_hosts_is_refused() {
    let refused = CleartextPolicy {
        build: AppBuild::Release,
        debug_hosts: vec!["10.0.2.2".to_owned()],
    }
    .declared();
    assert_eq!(
        refused,
        Err(MobileError::CleartextPolicyInvalid {
            fault: CleartextPolicyFault::ReleaseBuildDeclaresHosts
        })
    );
    let unreadable = CleartextPolicy {
        build: AppBuild::Debug,
        debug_hosts: vec!["http://10.0.2.2:8080".to_owned()],
    }
    .declared();
    assert_eq!(
        unreadable,
        Err(MobileError::CleartextPolicyInvalid {
            fault: CleartextPolicyFault::UnreadableHost
        })
    );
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
