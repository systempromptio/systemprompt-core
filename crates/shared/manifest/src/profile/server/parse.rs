//! Deserializers and serializers for the server configuration's checked fields.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::net::IpAddr;

use ipnet::IpNet;
use serde::{Deserialize, Deserializer, Serializer};
use systemprompt_identifiers::InstanceId;

use super::MAX_ROUTE_BODY_BYTES_LIMIT;

#[derive(Debug, thiserror::Error)]
#[error(
    "server.max_route_body_bytes is {0}; it must be between 1 and {MAX_ROUTE_BODY_BYTES_LIMIT}"
)]
struct InvalidRouteBodyCeiling(usize);

pub(super) fn deserialize_route_body_ceiling<'de, D>(deserializer: D) -> Result<usize, D::Error>
where
    D: Deserializer<'de>,
{
    let ceiling = usize::deserialize(deserializer)?;
    if ceiling == 0 || ceiling > MAX_ROUTE_BODY_BYTES_LIMIT {
        return Err(serde::de::Error::custom(InvalidRouteBodyCeiling(ceiling)));
    }
    Ok(ceiling)
}

#[derive(Debug, thiserror::Error)]
#[error("'{0}' is not a valid CIDR range or IP address")]
struct InvalidTrustedProxy(String);

fn parse_trusted_proxy(entry: &str) -> Result<IpNet, InvalidTrustedProxy> {
    let trimmed = entry.trim();
    if let Ok(net) = trimmed.parse::<IpNet>() {
        return Ok(net);
    }
    match trimmed.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => Ok(IpNet::from(ipnet::Ipv4Net::from(v4))),
        Ok(IpAddr::V6(v6)) => Ok(IpNet::from(ipnet::Ipv6Net::from(v6))),
        Err(_) => Err(InvalidTrustedProxy(trimmed.to_owned())),
    }
}

pub(super) fn deserialize_trusted_proxies<'de, D>(deserializer: D) -> Result<Vec<IpNet>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<String>::deserialize(deserializer)?;
    raw.iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| parse_trusted_proxy(s).map_err(serde::de::Error::custom))
        .collect()
}

pub(super) fn deserialize_instance_id<'de, D>(
    deserializer: D,
) -> Result<Option<InstanceId>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer)?
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| InstanceId::try_new(id).map_err(serde::de::Error::custom))
        .transpose()
}

pub(super) fn serialize_trusted_proxies<S>(nets: &[IpNet], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.collect_seq(nets.iter().map(ToString::to_string))
}
