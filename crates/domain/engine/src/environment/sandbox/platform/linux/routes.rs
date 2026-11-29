//! The routes of an allowlisted network: each destination's loopback address
//! inside the namespace, and the name file that points named hosts at them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};

use super::setup::MAX_ROUTES;
use crate::environment::error::EnvironmentError;
use crate::environment::policy::{NetworkPolicy, SandboxPolicy};

#[derive(Debug, Clone)]
pub(super) struct Route {
    pub(super) inside: SocketAddrV4,
    pub(super) host: String,
    pub(super) port: u16,
}

fn invalid(message: String) -> EnvironmentError {
    EnvironmentError::Io(io::Error::new(io::ErrorKind::InvalidInput, message))
}

pub(super) fn plan_routes(
    policy: &SandboxPolicy,
) -> Result<(Vec<Route>, Option<String>), EnvironmentError> {
    let NetworkPolicy::Allowlist(destinations) = &policy.network else {
        return Ok((Vec::new(), None));
    };
    if destinations.len() > MAX_ROUTES {
        return Err(invalid(format!(
            "a sandbox bridges at most {MAX_ROUTES} destinations, the policy names {}",
            destinations.len()
        )));
    }
    let mut named: BTreeMap<&str, Ipv4Addr> = BTreeMap::new();
    let mut routes = Vec::with_capacity(destinations.len());
    for destination in destinations {
        let host = destination.host.as_str();
        let ip = match host.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) if ip.is_loopback() => ip,
            Ok(_) => {
                return Err(invalid(format!(
                    "the sandbox reaches destinations by name or loopback address; {host} is \
                     neither"
                )));
            },
            Err(_) => {
                let next =
                    Ipv4Addr::new(127, 1, 0, u8::try_from(named.len() + 1).unwrap_or(u8::MAX));
                *named.entry(host).or_insert(next)
            },
        };
        routes.push(Route {
            inside: SocketAddrV4::new(ip, destination.port),
            host: host.to_owned(),
            port: destination.port,
        });
    }
    if named.is_empty() {
        return Ok((routes, None));
    }
    let mut hosts = String::new();
    if !named.contains_key("localhost") {
        hosts.push_str("127.0.0.1 localhost\n");
    }
    for (name, ip) in named {
        hosts.push_str(&format!("{ip} {name}\n"));
    }
    Ok((routes, Some(hosts)))
}
