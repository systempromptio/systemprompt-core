//! The one loopback-host predicate.
//!
//! A host is loopback when it is an IP literal whose address is loopback
//! (`127.0.0.0/8`, `::1`) or the name `localhost` (any case, at most one
//! trailing dot). Nothing else counts: no other name under `.localhost`, no
//! unspecified address (`0.0.0.0`, `::`), no IPv4-mapped IPv6 address, and no
//! prefix or substring of a longer name. Literals are parsed, never matched as
//! text. [`is_canonical_loopback_host`] / [`is_canonical_loopback_url`] accept
//! only `localhost`, `127.0.0.1` and `::1`, for decisions that prove authorship
//! or mirror another implementation's pattern.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[must_use]
pub fn is_loopback_host(host: &str) -> bool {
    if let Some(inner) = host.strip_prefix('[') {
        return inner
            .strip_suffix(']')
            .and_then(|literal| literal.parse::<Ipv6Addr>().ok())
            .is_some_and(|ip| ip.is_loopback());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return ip.is_loopback();
    }
    is_localhost_name(host)
}

#[must_use]
pub fn is_loopback_url(url: &url::Url) -> bool {
    url.host().is_some_and(|host| is_loopback_url_host(&host))
}

pub(super) fn is_loopback_url_host(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(name) => is_localhost_name(name),
        url::Host::Ipv4(ip) => ip.is_loopback(),
        url::Host::Ipv6(ip) => ip.is_loopback(),
    }
}

#[must_use]
pub fn is_canonical_loopback_host(host: &str) -> bool {
    ["localhost", "127.0.0.1", "[::1]", "::1"]
        .iter()
        .any(|canonical| host.eq_ignore_ascii_case(canonical))
}

#[must_use]
pub fn is_canonical_loopback_url(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip == Ipv4Addr::LOCALHOST,
        Some(url::Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        None => false,
    }
}

fn is_localhost_name(name: &str) -> bool {
    name.strip_suffix('.')
        .unwrap_or(name)
        .eq_ignore_ascii_case("localhost")
}
