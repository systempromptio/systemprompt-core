use systemprompt_models::net::{
    is_canonical_loopback_host, is_canonical_loopback_url, is_loopback_host, is_loopback_url,
};

const LOOPBACK_HOSTS: [&str; 10] = [
    "localhost",
    "LOCALHOST",
    "LocalHost",
    "localhost.",
    "127.0.0.1",
    "127.0.0.2",
    "127.255.255.254",
    "::1",
    "[::1]",
    "[0:0:0:0:0:0:0:1]",
];

const NOT_LOOPBACK_HOSTS: [&str; 30] = [
    "",
    "0.0.0.0",
    "::",
    "[::]",
    "[::ffff:127.0.0.1]",
    "::ffff:127.0.0.1",
    "127.0.0.1.evil.example",
    "localhost.evil.example",
    "evil-localhost",
    "notlocalhost",
    "api.localhost",
    "a.b.localhost.",
    "localhost..",
    ".localhost",
    "localhost:8080",
    "127.0.0.1:8080",
    "[::1]:8080",
    "[127.0.0.1]",
    "[::1",
    "::1]",
    "127.1",
    "0x7f.0.0.1",
    "2130706433",
    "10.0.0.1",
    "128.0.0.1",
    "example.com",
    "0177.0.0.1",
    "localhost@evil.example",
    "127.0.0.1.",
    "LOCALHOST..",
];

#[test]
fn loopback_hosts_are_loopback() {
    for host in LOOPBACK_HOSTS {
        assert!(is_loopback_host(host), "{host} must be loopback");
    }
}

#[test]
fn non_loopback_hosts_are_not_loopback() {
    for host in NOT_LOOPBACK_HOSTS {
        assert!(!is_loopback_host(host), "{host} must not be loopback");
    }
}

#[test]
fn loopback_urls_are_loopback() {
    for raw in [
        "http://localhost/",
        "http://LOCALHOST.:8080/",
        "http://127.0.0.1:8080/cb",
        "http://127.8.9.10/",
        "http://[::1]:8080/",
        "http://2130706433/",
        "http://0177.0.0.1/",
        "http://127.1/",
    ] {
        let url = url::Url::parse(raw).expect("url");
        assert!(is_loopback_url(&url), "{raw} must be loopback");
    }
}

#[test]
fn non_loopback_urls_are_not_loopback() {
    for raw in [
        "http://0.0.0.0/",
        "http://[::]/",
        "http://[::ffff:127.0.0.1]/",
        "http://127.0.0.1.evil.example/",
        "http://localhost.evil.example/",
        "http://api.localhost/",
        "http://example.com/",
        "http://user@example.com/",
        "file:///tmp/x",
        "mailto:someone@localhost",
        "http://localhost@evil.example/",
        "http://evil.example/?h=localhost",
    ] {
        let url = url::Url::parse(raw).expect("url");
        assert!(!is_loopback_url(&url), "{raw} must not be loopback");
    }
}

#[test]
fn canonical_loopback_hosts_are_only_the_three_canonical_forms() {
    for host in ["localhost", "LOCALHOST", "127.0.0.1", "[::1]", "::1"] {
        assert!(
            is_canonical_loopback_host(host),
            "{host} must be canonical loopback"
        );
    }
    for host in [
        "127.0.0.2",
        "localhost.",
        "[0:0:0:0:0:0:0:1]",
        "::ffff:127.0.0.1",
        "[::ffff:127.0.0.1]",
        "api.localhost",
        "127.0.0.1:8080",
        "",
    ] {
        assert!(
            !is_canonical_loopback_host(host),
            "{host} must not be canonical loopback"
        );
    }
}

#[test]
fn canonical_loopback_urls_are_only_the_three_canonical_forms() {
    for raw in [
        "http://localhost:8080/",
        "http://LOCALHOST/",
        "http://127.0.0.1:8080/",
        "http://[::1]:8080/",
        "http://[0:0:0:0:0:0:0:1]/",
    ] {
        let url = url::Url::parse(raw).expect("url");
        assert!(
            is_canonical_loopback_url(&url),
            "{raw} must be canonical loopback"
        );
    }
    for raw in [
        "http://127.0.0.2/",
        "http://localhost./",
        "http://[::ffff:127.0.0.1]/",
        "http://api.localhost/",
        "http://0.0.0.0/",
    ] {
        let url = url::Url::parse(raw).expect("url");
        assert!(
            !is_canonical_loopback_url(&url),
            "{raw} must not be canonical loopback"
        );
    }
}
